import {
  mount,
  nativeComponent,
  type NativeComponentRef,
  View,
  Text,
  signal,
  Scroll,
} from "nsh";
import { Window } from "nsh/desktop";

type PlayerState = "playing" | "paused" | "stopped" | "error";

type Track = {
  id: string;
  type: "audio" | "sub";
  title: string;
  lang?: string;
  selected: boolean;
};

const VlcPlayer = nativeComponent<
  { src?: string; volume?: number; muted?: boolean },
  {
    currentTime: { ms: number };
    duration: { ms: number };
    state: { state: PlayerState };
    volume: { volume: number };
    muted: { muted: boolean };
    tracks: { tracks: Track[] };
  }
>("dester.player.vlc", {
  props: ["src", "volume", "muted"],
  events: ["currentTime", "duration", "state", "volume", "muted", "tracks"],
});

const fmt = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${(s % 60).toString().padStart(2, "0")}`;
};

const BTN = "bg-white text-black p-3";

function App() {
  let player: NativeComponentRef | undefined;
  const state = signal<PlayerState | "idle">("idle");
  const currentTime = signal(0);
  const duration = signal(0);
  const muted = signal(false);
  const tracks = signal<Track[]>([]);
  const dialog = signal<"audio" | "sub" | null>(null);

  const hasSubtitle = () =>
    tracks().some((t) => t.type === "sub" && t.selected);

  return (
    <View class="flex-1 bg-black">
      <VlcPlayer
        ref={(n) => (player = n)}
        src="http://192.168.31.215:8096/Videos/2a71f2a17fb0fd246421dfc63626c15c/stream?static=true"
        muted={muted()}
        style={{ flex: 1, borderRadius: 8, overflow: "hidden" }}
        onState={(e) => state.set(e.state)}
        onCurrentTime={(e) => currentTime.set(e.ms)}
        onDuration={(e) => duration.set(e.ms)}
        onMuted={(e) => muted.set(e.muted)}
        onTracks={(e) => {
          tracks.set(e.tracks);
        }}
      />

      <View
        style={{
          flexDirection: "row",
          gap: 8,
          alignItems: "center",
          padding: 8,
          position: "absolute",
          paddingTop: 40,
          paddingLeft: 40,
        }}
      >
        <View
          class={BTN}
          onPress={() =>
            state() === "playing"
              ? player?.command("pause")
              : player?.command("play")
          }
        >
          <Text>{state() === "playing" ? "Pause" : "Play"}</Text>
        </View>

        <View
          class={BTN}
          onPress={() =>
            player?.command("seek", { ms: Math.max(0, currentTime() - 5000) })
          }
        >
          <Text>-5s</Text>
        </View>

        <View
          class={BTN}
          onPress={() => player?.command("seek", { ms: currentTime() + 5000 })}
        >
          <Text>+5s</Text>
        </View>

        <View class={BTN} onPress={() => muted.set(!muted())}>
          <Text>{muted() ? "Unmute" : "Mute"}</Text>
        </View>

        <View class={BTN}>
          <Text>{`${fmt(currentTime())} / ${fmt(duration())}`}</Text>
        </View>

        <View class={BTN} onPress={() => dialog.set("audio")}>
          <Text>Audio</Text>
        </View>

        <View class={BTN} onPress={() => dialog.set("sub")}>
          <Text>Subtitles</Text>
        </View>
      </View>

      {dialog() && (
        <View
          class="absolute inset-0 items-center justify-center"
          style={{ backgroundColor: "rgba(0,0,0,0.7)", zIndex: 100 }}
          onPress={() => dialog.set(null)}
        >
          <View
            style={{
              width: 320,
              maxHeight: 420,
              backgroundColor: "white",
              borderRadius: 12,
              padding: 16,
              gap: 12,
            }}
          >
            <Text>{dialog() === "audio" ? "Audio Track" : "Subtitles"}</Text>

            <Scroll style={{ maxHeight: 320 }}>
              {dialog() === "sub" && (
                <View
                  class="p-3"
                  onPress={() => player?.command("subtitleTrack", { id: "" })}
                >
                  <Text>{hasSubtitle() ? "Off" : "✓ Off"}</Text>
                </View>
              )}

              {tracks()
                .filter((track) => track.type === dialog())
                .map((track) => (
                  <View
                    class="p-3"
                    onPress={() =>
                      player?.command(
                        track.type === "audio" ? "audioTrack" : "subtitleTrack",
                        { id: track.id },
                      )
                    }
                  >
                    <Text>
                      {track.selected ? "✓ " : ""}
                      {track.title}
                      {track.lang ? ` (${track.lang})` : ""}
                    </Text>
                  </View>
                ))}
            </Scroll>

            <View class="p-3 items-center" onPress={() => dialog.set(null)}>
              <Text>Cancel</Text>
            </View>
          </View>
        </View>
      )}
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
