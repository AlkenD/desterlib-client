#import "PlayerView.h"
#import <Foundation/Foundation.h>
#import <VLCKit/VLCKit.h>

#include "PlayerBackend.h"
#include <string.h>

// ─────────────────────────────────────────────────────────────
// Backend protocol
// ─────────────────────────────────────────────────────────────

@protocol PlayerBackend <NSObject>
- (PlayerView *)view;
- (void)setProp:(NSString *)name value:(id)value;
- (void)command:(NSString *)name args:(id)args;
- (void)teardown;
@end

// ─────────────────────────────────────────────────────────────
// VLC backend
// ─────────────────────────────────────────────────────────────

@interface VlcBackend : NSObject <PlayerBackend, VLCMediaPlayerDelegate>
@property(nonatomic, strong) PlayerView *view;
@property(nonatomic, strong) VLCMediaPlayer *player;
@property(nonatomic, assign) EmitFn emitFn;
@property(nonatomic, assign) void *emitUser;
@property(nonatomic, copy) NSString *src;

// dedup state
@property(nonatomic, assign) int lastTimeMs;
@property(nonatomic, strong) NSNumber *lastDurationMs;
@property(nonatomic, strong) NSNumber *lastVolume;
@property(nonatomic, strong) NSNumber *lastMuted;
@property(nonatomic, strong) NSNumber *lastSubtitleTrackID;

// buffered values set before player.audio exists
@property(nonatomic, strong) NSNumber *pendingVolume;
@property(nonatomic, strong) NSNumber *pendingMuted;

- (instancetype)initWithEmit:(EmitFn)emit user:(void *)user;
@end

@implementation VlcBackend

- (instancetype)initWithEmit:(EmitFn)emit user:(void *)user {
  self = [super init];
  if (!self)
    return nil;

  _emitFn = emit;
  _emitUser = user;
  _lastTimeMs = -1;

  _player = [[VLCMediaPlayer alloc]
      initWithOptions:@[ @"--vout=samplebufferdisplay" ]];

  _view = [[PlayerView alloc] initWithFrame:CGRectZero];
#if TARGET_OS_OSX
  _view.wantsLayer = YES;
  _view.layer.backgroundColor = NSColor.blackColor.CGColor;
#else
  _view.layer.backgroundColor = UIColor.blackColor.CGColor;
#endif

  _player.drawable = _view;
  _player.delegate = self;
  return self;
}

// ── emit helper ──

- (void)emit:(NSString *)name payload:(id)payload {
  if (!self.emitFn)
    return;
  NSError *err = nil;
  NSData *data =
      [NSJSONSerialization dataWithJSONObject:payload
                                      options:NSJSONWritingFragmentsAllowed
                                        error:&err];
  if (!data)
    return;
  NSString *json = [[NSString alloc] initWithData:data
                                         encoding:NSUTF8StringEncoding];
  if (!json)
    return;
  self.emitFn(self.emitUser, name.UTF8String, json.UTF8String);
}

// ── props ──

- (void)setProp:(NSString *)name value:(id)value {
  if ([name isEqualToString:@"src"]) {
    NSString *s = [value isKindOfClass:NSString.class] ? value : nil;
    NSURL *url = s ? [NSURL URLWithString:s] : nil;
    if (!url) {
      self.src = nil;
      [self.player stop];
      return;
    }
    if ([s isEqualToString:self.src])
      return;
    self.src = s;
    self.player.media = [[VLCMedia alloc] initWithURL:url];
    [self.player play];

  } else if ([name isEqualToString:@"volume"]) {
    NSNumber *v = [value isKindOfClass:NSNumber.class] ? value : nil;
    if (!v)
      return;
    int clamped = MAX(0, MIN(200, v.intValue));
    VLCAudio *audio = self.player.audio;
    if (audio) {
      audio.volume = clamped;
      [self emitVolumeIfChanged];
    } else {
      self.pendingVolume = @(clamped);
    }

  } else if ([name isEqualToString:@"muted"]) {
    NSNumber *b = [value isKindOfClass:NSNumber.class] ? value : nil;
    if (!b)
      return;
    VLCAudio *audio = self.player.audio;
    if (audio) {
      audio.muted = b.boolValue;
      [self emitMutedIfChanged];
    } else {
      self.pendingMuted = b;
    }
  }
}

// ── commands ──

- (void)command:(NSString *)name args:(id)args {
  NSDictionary *d = [args isKindOfClass:NSDictionary.class] ? args : nil;

  if ([name isEqualToString:@"play"]) {
    [self.player play];

  } else if ([name isEqualToString:@"pause"]) {
    [self.player pause];

  } else if ([name isEqualToString:@"seek"]) {
    NSNumber *ms = [d[@"ms"] isKindOfClass:NSNumber.class] ? d[@"ms"] : nil;
    if (ms) {
      self.player.time = [[VLCTime alloc] initWithInt:(int)ms.intValue];
    }

  } else if ([name isEqualToString:@"getTracks"]) {
    [self emitTracks];

  } else if ([name isEqualToString:@"audioTrack"]) {
    NSNumber *idNum = [d[@"id"] isKindOfClass:NSNumber.class] ? d[@"id"] : nil;
    if (!idNum)
      return;
    int trackId = idNum.intValue;
    NSArray<VLCMediaPlayerTrack *> *tracks = self.player.audioTracks;
    if (trackId >= 0 && trackId < (int)tracks.count) {
      tracks[trackId].selectedExclusively = YES;
    }
    [self emitTracks];

  } else if ([name isEqualToString:@"subtitleTrack"]) {
    NSNumber *idNum = [d[@"id"] isKindOfClass:NSNumber.class] ? d[@"id"] : nil;
    if (!idNum)
      return;
    int trackId = idNum.intValue;
    if (trackId == -1) {
      [self.player deselectAllTextTracks];
      self.lastSubtitleTrackID = nil;
    } else {
      NSArray<VLCMediaPlayerTrack *> *tracks = self.player.textTracks;
      if (trackId >= 0 && trackId < (int)tracks.count) {
        tracks[trackId].selectedExclusively = YES;
        self.lastSubtitleTrackID = @(trackId);
      }
    }
    [self emitTracks];

  } else if ([name isEqualToString:@"subtitles"]) {
    NSNumber *enNum =
        [d[@"enabled"] isKindOfClass:NSNumber.class] ? d[@"enabled"] : nil;
    if (!enNum)
      return;
    BOOL enabled = enNum.boolValue;
    NSArray<VLCMediaPlayerTrack *> *tracks = self.player.textTracks;

    if (enabled) {
      NSNumber *lastId = self.lastSubtitleTrackID;
      if (lastId && lastId.intValue >= 0 &&
          lastId.intValue < (int)tracks.count) {
        tracks[lastId.intValue].selectedExclusively = YES;
      } else if (tracks.count > 0) {
        tracks[0].selectedExclusively = YES;
        self.lastSubtitleTrackID = @(0);
      }
    } else {
      for (NSUInteger i = 0; i < tracks.count; i++) {
        if (tracks[i].isSelected) {
          self.lastSubtitleTrackID = @(i);
          break;
        }
      }
      [self.player deselectAllTextTracks];
    }
    [self emitTracks];
  }
}

- (void)teardown {
  self.player.delegate = nil;
  [self.player stop];
}

// ── VLCMediaPlayerDelegate ──

- (void)mediaPlayerStateChanged:(VLCMediaPlayerState)newState {
  NSString *stateStr = nil;
  switch (newState) {
  case VLCMediaPlayerStatePlaying:
    stateStr = @"playing";
    break;
  case VLCMediaPlayerStatePaused:
    stateStr = @"paused";
    break;
  case VLCMediaPlayerStateStopped:
    stateStr = @"stopped";
    break;
  case VLCMediaPlayerStateError:
    stateStr = @"error";
    break;
  default:
    break;
  }
  if (stateStr) {
    [self emit:@"state" payload:@{@"state" : stateStr}];
  }

  [self applyPendingAudio];
  [self emitDurationIfChanged];
  [self emitVolumeIfChanged];
  [self emitMutedIfChanged];
  [self emitTracks];
}

- (void)mediaPlayerTimeChanged:(NSNotification *)aNotification {
  int ms = self.player.time.intValue;
  if (ms >= 0 && ms != self.lastTimeMs) {
    self.lastTimeMs = ms;
    [self emit:@"currentTime" payload:@{@"ms" : @(ms)}];
  }
}

// ── emitters ──

- (void)applyPendingAudio {
  VLCAudio *audio = self.player.audio;
  if (!audio)
    return;
  if (self.pendingVolume) {
    audio.volume = self.pendingVolume.intValue;
    self.pendingVolume = nil;
  }
  if (self.pendingMuted) {
    audio.muted = self.pendingMuted.boolValue;
    self.pendingMuted = nil;
  }
}

- (void)emitTracks {
  NSMutableArray *tracks = [NSMutableArray array];

  NSArray<VLCMediaPlayerTrack *> *audioTracks = self.player.audioTracks;
  for (NSUInteger i = 0; i < audioTracks.count; i++) {
    VLCMediaPlayerTrack *track = audioTracks[i];
    [tracks addObject:@{
      @"id" : @(i),
      @"type" : @"audio",
      @"title" : track.trackName ?: @"",
      @"selected" : @(track.isSelected),
    }];
  }

  NSArray<VLCMediaPlayerTrack *> *textTracks = self.player.textTracks;
  for (NSUInteger i = 0; i < textTracks.count; i++) {
    VLCMediaPlayerTrack *track = textTracks[i];
    [tracks addObject:@{
      @"id" : @(i),
      @"type" : @"sub",
      @"title" : track.trackName ?: @"",
      @"selected" : @(track.isSelected),
    }];
  }

  [self emit:@"tracks" payload:@{@"tracks" : tracks}];
}

- (void)emitDurationIfChanged {
  VLCTime *length = self.player.media.length;
  if (!length || length.intValue <= 0)
    return;
  int ms = length.intValue;
  if (self.lastDurationMs && self.lastDurationMs.intValue == ms)
    return;
  self.lastDurationMs = @(ms);
  [self emit:@"duration" payload:@{@"ms" : @(ms)}];
}

- (void)emitVolumeIfChanged {
  VLCAudio *audio = self.player.audio;
  if (!audio)
    return;
  if (!self.lastVolume || self.lastVolume.intValue != audio.volume) {
    self.lastVolume = @(audio.volume);
    [self emit:@"volume" payload:@{@"volume" : @(audio.volume)}];
  }
}

- (void)emitMutedIfChanged {
  VLCAudio *audio = self.player.audio;
  if (!audio)
    return;
  if (!self.lastMuted || self.lastMuted.boolValue != audio.muted) {
    self.lastMuted = @(audio.muted);
    [self emit:@"muted" payload:@{@"muted" : @(audio.muted)}];
  }
}

@end

// ─────────────────────────────────────────────────────────────
// JSON parsing (mirrors the Swift `parse(_:)`)
// ─────────────────────────────────────────────────────────────

static id parseJSON(const char *json) {
  if (!json)
    return nil;
  NSString *s = [NSString stringWithUTF8String:json];
  if (!s)
    return nil;
  NSData *data = [s dataUsingEncoding:NSUTF8StringEncoding];
  NSError *err = nil;
  id value =
      [NSJSONSerialization JSONObjectWithData:data
                                      options:NSJSONReadingFragmentsAllowed
                                        error:&err];
  if ([value isKindOfClass:NSNull.class])
    return nil;
  return value;
}

// ─────────────────────────────────────────────────────────────
// FFI exports
// ─────────────────────────────────────────────────────────────

void *dester_player_new(const char *kind, EmitFn emit, void *user) {
  if (!kind || strcmp(kind, "vlc") != 0)
    return NULL;
  VlcBackend *backend = [[VlcBackend alloc] initWithEmit:emit user:user];
  return (__bridge_retained void *)backend;
}

void *dester_player_view(void *h) {
  if (!h)
    return NULL;
  VlcBackend *b = (__bridge VlcBackend *)h;
  return (__bridge void *)b.view;
}

void dester_player_set_prop(void *h, const char *name, const char *json) {
  if (!h || !name)
    return;
  VlcBackend *b = (__bridge VlcBackend *)h;
  [b setProp:[NSString stringWithUTF8String:name] value:parseJSON(json)];
}

void dester_player_command(void *h, const char *name, const char *json) {
  if (!h || !name)
    return;
  VlcBackend *b = (__bridge VlcBackend *)h;
  [b command:[NSString stringWithUTF8String:name] args:parseJSON(json)];
}

void dester_player_free(void *h) {
  if (!h)
    return;
  VlcBackend *b = (__bridge_transfer VlcBackend *)h;
  [b teardown];
  // ARC releases `b` here
}
