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

// Dedup state
@property(nonatomic, assign) int lastTimeMs;
@property(nonatomic, strong) NSNumber *lastDurationMs;
@property(nonatomic, strong) NSNumber *lastVolume;
@property(nonatomic, strong) NSNumber *lastMuted;

// Remembered for re-enabling subtitles
@property(nonatomic, copy) NSString *lastSubtitleTrackID;

// Buffered values set before player.audio exists
@property(nonatomic, strong) NSNumber *pendingVolume;
@property(nonatomic, strong) NSNumber *pendingMuted;

// Lifecycle
@property(nonatomic, assign) BOOL tornDown;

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
  if (!self.emitFn || self.tornDown)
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

// ── track helpers ──

- (VLCMediaPlayerTrack *)trackWithId:(NSString *)trackId
                                  in:(NSArray<VLCMediaPlayerTrack *> *)tracks {
  for (VLCMediaPlayerTrack *track in tracks) {
    if ([track.trackId isEqualToString:trackId])
      return track;
  }
  return nil;
}

// Coalescing onto the next main-queue turn lets VLC finish updating first.
- (void)refreshTracks {
  dispatch_async(dispatch_get_main_queue(), ^{
    [self emitTracks];
  });
}

// ── props ──

- (void)setProp:(NSString *)name value:(id)value {
  if (self.tornDown)
    return;

  if ([name isEqualToString:@"src"]) {
    NSString *s = [value isKindOfClass:NSString.class] ? value : nil;
    NSURL *url = s ? [NSURL URLWithString:s] : nil;

    if (!url) {
      self.src = nil;
      self.lastTimeMs = -1;
      self.lastDurationMs = nil;
      self.lastSubtitleTrackID = nil;
      [self.player stop];
      [self emit:@"tracks" payload:@{@"tracks" : @[]}];
      return;
    }

    if ([s isEqualToString:self.src])
      return;

    self.src = s;
    self.lastTimeMs = -1;
    self.lastDurationMs = nil;
    self.lastSubtitleTrackID = nil;

    [self emit:@"tracks" payload:@{@"tracks" : @[]}];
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
  if (self.tornDown)
    return;

  NSDictionary *d = [args isKindOfClass:NSDictionary.class] ? args : nil;
  NSString *trackId = [d[@"id"] isKindOfClass:NSString.class] ? d[@"id"] : nil;

  if ([name isEqualToString:@"play"]) {
    [self.player play];

  } else if ([name isEqualToString:@"pause"]) {
    [self.player pause];

  } else if ([name isEqualToString:@"seek"]) {
    NSNumber *ms = [d[@"ms"] isKindOfClass:NSNumber.class] ? d[@"ms"] : nil;
    if (ms) {
      self.player.time = [[VLCTime alloc] initWithInt:ms.intValue];
    }

  } else if ([name isEqualToString:@"getTracks"]) {
    [self emitTracks];

  } else if ([name isEqualToString:@"audioTrack"]) {
    if (!trackId)
      return;

    [self trackWithId:trackId in:self.player.audioTracks].selectedExclusively =
        YES;

  } else if ([name isEqualToString:@"subtitleTrack"]) {
    if (!trackId)
      return;

    if (trackId.length == 0) { // empty string means "Off"
      [self.player deselectAllTextTracks];
      self.lastSubtitleTrackID = nil;
    } else {
      VLCMediaPlayerTrack *track = [self trackWithId:trackId
                                                  in:self.player.textTracks];
      if (!track)
        return;

      track.selectedExclusively = YES;
      self.lastSubtitleTrackID = trackId;
    }

  } else if ([name isEqualToString:@"subtitles"]) {
    NSNumber *enabled =
        [d[@"enabled"] isKindOfClass:NSNumber.class] ? d[@"enabled"] : nil;
    if (!enabled)
      return;

    NSArray<VLCMediaPlayerTrack *> *tracks = self.player.textTracks;

    if (enabled.boolValue) {
      VLCMediaPlayerTrack *track = [self trackWithId:self.lastSubtitleTrackID
                                                  in:tracks]
                                       ?: tracks.firstObject;
      track.selectedExclusively = YES;
      self.lastSubtitleTrackID = track.trackId;
    } else {
      for (VLCMediaPlayerTrack *track in tracks) {
        if (track.isSelected) {
          self.lastSubtitleTrackID = track.trackId;
          break;
        }
      }
      [self.player deselectAllTextTracks];
    }
  }
}

// ── teardown ──

- (void)teardown {
  if (self.tornDown)
    return;

  self.tornDown = YES;
  self.emitFn = NULL;
  self.emitUser = NULL;

  self.player.delegate = nil;
  self.player.drawable = nil;
  [self.player stop];

  self.player = nil;
  self.view = nil;
}

// ── VLCMediaPlayerDelegate ──

- (void)mediaPlayerStateChanged:(VLCMediaPlayerState)newState {
  if (self.tornDown)
    return;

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
  [self refreshTracks];
}

- (void)mediaPlayerTrackAdded:(NSString *)trackId
                     withType:(VLCMediaTrackType)trackType {
  [self refreshTracks];
}

- (void)mediaPlayerTrackRemoved:(NSString *)trackId
                       withType:(VLCMediaTrackType)trackType {
  [self refreshTracks];
}

- (void)mediaPlayerTrackUpdated:(NSString *)trackId
                       withType:(VLCMediaTrackType)trackType {
  [self refreshTracks];
}

- (void)mediaPlayerTrackSelected:(VLCMediaTrackType)trackType
                      selectedId:(NSString *)selectedId
                    unselectedId:(NSString *)unselectedId {
  [self refreshTracks];
}

- (void)mediaPlayerTimeChanged:(NSNotification *)aNotification {
  if (self.tornDown)
    return;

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
  if (self.tornDown)
    return;

  NSMutableArray *tracks = [NSMutableArray array];

  for (VLCMediaPlayerTrack *track in self.player.audioTracks) {
    [tracks addObject:@{
      @"id" : track.trackId,
      @"type" : @"audio",
      @"title" : track.trackName ?: @"",
      @"selected" : @(track.isSelected),
    }];
  }

  for (VLCMediaPlayerTrack *track in self.player.textTracks) {
    [tracks addObject:@{
      @"id" : track.trackId,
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
// JSON parsing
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
}
