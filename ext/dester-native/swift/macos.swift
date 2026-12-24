import AppKit
import VLCKit

public typealias EmitFn =
    @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> Void

protocol PlayerBackend: AnyObject {
    var view: NSView { get }
    func setProp(_ name: String, _ value: Any?)
    func command(_ name: String, _ args: Any?)
    func teardown()
}

final class VlcBackend: NSObject, PlayerBackend, VLCMediaPlayerDelegate {
    let view = NSView(frame: .zero)
    private let player = VLCMediaPlayer(options: ["--vout=samplebufferdisplay"])
    private let emit: (String, Any) -> Void
    private var src: String?

    // ── dedup (avoid re-emitting identical values) ──
    private var lastTimeMs: Int = -1
    private var lastDurationMs: Int?
    private var lastVolume: Int32?
    private var lastMuted: Bool?
    private var lastSubtitleTrackID: Int?

    // ── buffered values set before player.audio exists ──
    private var pendingVolume: Int?
    private var pendingMuted: Bool?

    init(emit: @escaping (String, Any) -> Void) {
        self.emit = emit
        super.init()
        view.wantsLayer = true
        view.layer?.backgroundColor = NSColor.black.cgColor
        player.drawable = view
        player.delegate = self
    }

    // ── props ──

    func setProp(_ name: String, _ value: Any?) {
        switch name {
        case "src":
            guard let s = value as? String, let url = URL(string: s) else {
                src = nil
                player.stop()
                return
            }
            if s == src { return }
            src = s
            player.media = VLCMedia(url: url)
            player.play()
        case "volume":
            if let v = value as? Int {
                let clamped = max(0, min(200, v))
                if let audio = player.audio {
                    audio.volume = Int32(clamped)
                    emitVolumeIfChanged()
                } else {
                    pendingVolume = clamped
                }
            }
        case "muted":
            if let b = value as? Bool {
                if let audio = player.audio {
                    audio.isMuted = b
                    emitMutedIfChanged()
                } else {
                    pendingMuted = b
                }
            }
        default: break
        }
    }

    // ── commands ──

    func command(_ name: String, _ args: Any?) {
        switch name {
        case "play":
            player.play()

        case "pause":
            player.pause()

        case "seek":
            if let ms = (args as? [String: Any])?["ms"] as? Int {
                player.time = VLCTime(int: Int32(ms))
            }

        case "getTracks":
            emitTracks()

        case "audioTrack":
            if let id = (args as? [String: Any])?["id"] as? Int {
                let tracks = player.audioTracks

                if tracks.indices.contains(id) {
                    tracks[id].isSelectedExclusively = true
                }

                emitTracks()
            }

        case "subtitleTrack":
            if let id = (args as? [String: Any])?["id"] as? Int {
                if id == -1 {
                    player.deselectAllTextTracks()
                    lastSubtitleTrackID = nil
                } else {
                    let tracks = player.textTracks

                    if tracks.indices.contains(id) {
                        tracks[id].isSelectedExclusively = true
                        lastSubtitleTrackID = id
                    }
                }

                emitTracks()
            }

        case "subtitles":
            if let enabled = (args as? [String: Any])?["enabled"] as? Bool {
                if enabled {
                    let tracks = player.textTracks

                    if let id = lastSubtitleTrackID,
                        tracks.indices.contains(id)
                    {
                        tracks[id].isSelectedExclusively = true
                    } else if let index = tracks.indices.first {
                        tracks[index].isSelectedExclusively = true
                        lastSubtitleTrackID = index
                    }
                } else {
                    let tracks = player.textTracks

                    if let index = tracks.firstIndex(where: { $0.isSelected }) {
                        lastSubtitleTrackID = index
                    }

                    player.deselectAllTextTracks()
                }

                emitTracks()
            }

        default:
            break
        }
    }

    func teardown() {
        player.delegate = nil
        player.stop()
    }

    // ── VLCMediaPlayerDelegate ──

    func mediaPlayerStateChanged(_ newState: VLCMediaPlayerState) {
        let stateStr: String?
        switch newState {
        case .playing: stateStr = "playing"
        case .paused: stateStr = "paused"
        case .stopped: stateStr = "stopped"
        case .error: stateStr = "error"
        default: stateStr = nil
        }
        if let s = stateStr {
            emit("state", ["state": s])
        }

        // Refresh all derived state on every transition (dedup prevents noise)
        applyPendingAudio()
        emitDurationIfChanged()
        emitVolumeIfChanged()
        emitMutedIfChanged()
        emitTracks()
    }

    func mediaPlayerTimeChanged(_ notification: Notification) {
        let ms = Int(player.time.intValue)
        if ms >= 0 && ms != lastTimeMs {
            lastTimeMs = ms
            emit("currentTime", ["ms": ms])
        }
    }

    // ── emitters ──

    private func applyPendingAudio() {
        guard let audio = player.audio else { return }
        if let v = pendingVolume {
            audio.volume = Int32(v)
            pendingVolume = nil
        }
        if let m = pendingMuted {
            audio.isMuted = m
            pendingMuted = nil
        }
    }

    private func emitTracks() {
        var tracks: [[String: Any]] = []

        for (index, track) in player.audioTracks.enumerated() {
            tracks.append([
                "id": index,
                "type": "audio",
                "title": track.trackName,
                "selected": track.isSelected,
            ])
        }

        for (index, track) in player.textTracks.enumerated() {
            tracks.append([
                "id": index,
                "type": "sub",
                "title": track.trackName,
                "selected": track.isSelected,
            ])
        }

        emit("tracks", ["tracks": tracks])
    }

    private func emitDurationIfChanged() {
        guard let length = player.media?.length, length.intValue > 0 else { return }
        let ms = Int(length.intValue)
        if ms != lastDurationMs {
            lastDurationMs = ms
            emit("duration", ["ms": ms])
        }
    }

    private func emitVolumeIfChanged() {
        guard let audio = player.audio else { return }
        if audio.volume != lastVolume {
            lastVolume = audio.volume
            emit("volume", ["volume": Int(audio.volume)])
        }
    }

    private func emitMutedIfChanged() {
        guard let audio = player.audio else { return }
        if audio.isMuted != lastMuted {
            lastMuted = audio.isMuted
            emit("muted", ["muted": audio.isMuted])
        }
    }
}

// ─── FFI exports ───

private final class Box {
    let backend: PlayerBackend
    init(_ b: PlayerBackend) { backend = b }
}

private func box(_ h: UnsafeMutableRawPointer) -> Box {
    Unmanaged<Box>.fromOpaque(h).takeUnretainedValue()
}

private func parse(_ json: UnsafePointer<CChar>) -> Any? {
    let data = Data(String(cString: json).utf8)
    let value = try? JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed])
    return value is NSNull ? nil : value
}

@_cdecl("dester_player_new")
public func dester_player_new(
    _ kind: UnsafePointer<CChar>,
    _ emit: EmitFn,
    _ user: UnsafeMutableRawPointer?
) -> UnsafeMutableRawPointer? {
    let send: (String, Any) -> Void = { name, payload in
        guard
            let data = try? JSONSerialization.data(
                withJSONObject: payload, options: [.fragmentsAllowed]),
            let json = String(data: data, encoding: .utf8)
        else { return }
        name.withCString { n in json.withCString { j in emit(user, n, j) } }
    }
    let backend: PlayerBackend
    switch String(cString: kind) {
    case "vlc": backend = VlcBackend(emit: send)
    default: return nil
    }
    return Unmanaged.passRetained(Box(backend)).toOpaque()
}

@_cdecl("dester_player_view")
public func dester_player_view(_ h: UnsafeMutableRawPointer) -> UnsafeMutableRawPointer {
    Unmanaged.passUnretained(box(h).backend.view).toOpaque()
}

@_cdecl("dester_player_set_prop")
public func dester_player_set_prop(
    _ h: UnsafeMutableRawPointer, _ name: UnsafePointer<CChar>, _ json: UnsafePointer<CChar>
) {
    box(h).backend.setProp(String(cString: name), parse(json))
}

@_cdecl("dester_player_command")
public func dester_player_command(
    _ h: UnsafeMutableRawPointer, _ name: UnsafePointer<CChar>, _ json: UnsafePointer<CChar>
) {
    box(h).backend.command(String(cString: name), parse(json))
}

@_cdecl("dester_player_free")
public func dester_player_free(_ h: UnsafeMutableRawPointer) {
    box(h).backend.teardown()
    Unmanaged<Box>.fromOpaque(h).release()
}
