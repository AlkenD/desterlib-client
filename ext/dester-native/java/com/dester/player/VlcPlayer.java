package com.dester.player;

import android.content.Context;
import android.net.Uri;
import android.view.View;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.json.JSONTokener;
import org.videolan.libvlc.LibVLC;
import org.videolan.libvlc.Media;
import org.videolan.libvlc.MediaPlayer;
import org.videolan.libvlc.util.VLCVideoLayout;

public final class VlcPlayer {

    private static native void nativeEmit(
        long handle,
        String name,
        String json
    );

    private final LibVLC vlc;
    private final MediaPlayer player;
    private final VLCVideoLayout layout;

    private long handle;
    private int volume = 100;
    private boolean muted;

    public VlcPlayer(Context context, long handle) {
        this.handle = handle;

        vlc = new LibVLC(context.getApplicationContext());
        player = new MediaPlayer(vlc);

        layout = new VLCVideoLayout(context);
        player.attachViews(layout, null, true, false);

        player.setEventListener(e -> {
            switch (e.type) {
                case MediaPlayer.Event.Playing:
                    emit("state", "state", "playing");
                    emitTracks();
                    break;
                case MediaPlayer.Event.Paused:
                    emit("state", "state", "paused");
                    break;
                case MediaPlayer.Event.Stopped:
                    emit("state", "state", "stopped");
                    break;
                case MediaPlayer.Event.EncounteredError:
                    emit("state", "state", "error");
                    break;
                case MediaPlayer.Event.TimeChanged:
                    emit("currentTime", "ms", e.getTimeChanged());
                    break;
                case MediaPlayer.Event.LengthChanged:
                    emit("duration", "ms", e.getLengthChanged());
                    break;
                case MediaPlayer.Event.ESAdded:
                case MediaPlayer.Event.ESDeleted:
                case MediaPlayer.Event.ESSelected:
                    emitTracks();
                    break;
                default:
                    break;
            }
        });
    }

    public View getView() {
        return layout;
    }

    public void setProp(String name, String json) throws JSONException {
        Object value = new JSONTokener(json).nextValue();

        if (name.equals("src") && value instanceof String) {
            Media media = new Media(vlc, Uri.parse((String) value));
            player.setMedia(media);
            media.release();
            player.play();
        } else if (name.equals("volume") && value instanceof Number) {
            volume = ((Number) value).intValue();
            applyVolume();
        } else if (name.equals("muted")) {
            muted = Boolean.TRUE.equals(value);
            applyVolume();
        }
    }

    public void command(String name, String json) throws JSONException {
        Object parsed = new JSONTokener(json).nextValue();

        JSONObject args =
            parsed instanceof JSONObject
                ? (JSONObject) parsed
                : new JSONObject();

        Integer trackId = parseTrackId(args);

        switch (name) {
            case "play":
                player.play();
                break;
            case "pause":
                player.pause();
                break;
            case "seek":
                if (args.has("ms")) {
                    player.setTime(args.getLong("ms"));
                }
                break;
            case "getTracks":
                emitTracks();
                break;
            case "audioTrack":
                if (trackId != null) {
                    player.setAudioTrack(trackId);
                }
                break;
            case "subtitleTrack":
                player.setSpuTrack(trackId == null ? -1 : trackId);
                break;
            default:
                break;
        }
    }

    private Integer parseTrackId(JSONObject args) {
        Object value = args.opt("id");

        if (value == null || value == JSONObject.NULL) {
            return null;
        }

        try {
            return Integer.parseInt(value.toString());
        } catch (NumberFormatException ignored) {
            return null;
        }
    }

    public void destroy() {
        handle = 0;

        player.setEventListener(null);
        player.stop();
        player.detachViews();
        player.release();

        vlc.release();
    }

    private void applyVolume() {
        player.setVolume(muted ? 0 : volume);
        emit("muted", "muted", muted);
    }

    private void emit(String event, String key, Object value) {
        try {
            send(event, new JSONObject().put(key, value));
        } catch (JSONException ignored) {}
    }

    private void emitTracks() {
        try {
            JSONArray tracks = new JSONArray();

            addTracks(
                tracks,
                player.getAudioTracks(),
                player.getAudioTrack(),
                "audio"
            );

            addTracks(
                tracks,
                player.getSpuTracks(),
                player.getSpuTrack(),
                "sub"
            );

            send("tracks", new JSONObject().put("tracks", tracks));
        } catch (JSONException ignored) {}
    }

    private void addTracks(
        JSONArray out,
        MediaPlayer.TrackDescription[] descriptions,
        int selectedId,
        String kind
    ) throws JSONException {
        if (descriptions == null) return;

        for (MediaPlayer.TrackDescription track : descriptions) {
            out.put(
                new JSONObject()
                    .put("id", track.id)
                    .put("type", kind)
                    .put("title", track.name == null ? "" : track.name)
                    .put("selected", track.id == selectedId)
            );
        }
    }

    private void send(String event, JSONObject data) {
        if (handle != 0) {
            nativeEmit(handle, event, data.toString());
        }
    }
}
