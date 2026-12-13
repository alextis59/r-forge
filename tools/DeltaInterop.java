package forge.gamemodes.replay;

import forge.gamemodes.net.event.GuiGameEvent;
import forge.gamemodes.net.CompatibleObjectDecoder;
import forge.gamemodes.net.CompatibleObjectEncoder;
import forge.gamemodes.net.DeltaPacket;
import forge.gamemodes.net.ProtocolMethod;
import forge.trackable.TrackableProperty;
import io.netty.buffer.Unpooled;
import io.netty.buffer.UnpooledByteBufAllocator;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

public final class DeltaInterop {
    private static final String SHARED = "même 🧪";
    private static List<DeltaPacket> fixtures() {
        var changed = new HashMap<Integer, Map<TrackableProperty, Object>>();
        var first = new LinkedHashMap<TrackableProperty, Object>();
        first.put(TrackableProperty.Power, 3);
        first.put(TrackableProperty.Name, SHARED);
        changed.put(1, first);
        var second = new EnumMap<TrackableProperty, Object>(TrackableProperty.class);
        second.put(TrackableProperty.Life, 20);
        second.put(TrackableProperty.Toughness, 5);
        second.put(TrackableProperty.MaxHandSize, 7);
        changed.put(2, second);
        var added = new LinkedHashMap<Integer, Map<TrackableProperty, Object>>();
        var newProperties = new EnumMap<TrackableProperty, Object>(second);
        newProperties.put(TrackableProperty.Name, SHARED);
        newProperties.put(TrackableProperty.IsAI, false);
        newProperties.put(TrackableProperty.Description, null);
        added.put(-17, newProperties);
        added.put(3, second);
        added.put(4, second);
        added.put(5, Collections.emptyMap());

        return List.of(
                new DeltaPacket(1, null, null, 0, null),
                new DeltaPacket(73, null, null, 99, new int[] {1, 5}),
                new DeltaPacket(4, changed, null, 0, null),
                new DeltaPacket(5, changed, added, 17, new int[] {3, 12}),
                DeltaPacket.eventsOnly(List.of("opaque event")));
    }

    private static String describeMap(Map<Integer, Map<TrackableProperty, Object>> map, boolean ordered) {
        var rows = new ArrayList<String>();
        for (var entry : map.entrySet()) {
            String properties = entry.getValue().entrySet().stream()
                    .map(p -> p.getKey() + "=" + p.getValue())
                    .sorted().collect(Collectors.joining(","));
            rows.add(entry.getKey() + "[" + properties + "]");
        }
        if (!ordered) Collections.sort(rows);
        return String.join(";", rows);
    }

    private static String describe(DeltaPacket packet) {
        if (packet.hasEvents()) return "delta carries events";
        return packet.getSequenceNumber() + "|" + packet.getChecksum() + "|"
                + (packet.hasChecksum() ? Arrays.toString(packet.getChecksumProperties()) : "-") + "|"
                + packet.getApproximateSize() + "|" + describeMap(packet.getObjectDeltas(), false) + "|"
                + describeMap(packet.getNewObjects(), true);
    }

    private static void writeFrames(Path path, Path replayPath) throws Exception {
        var encoder = new CompatibleObjectEncoder(null);
        var replay = new ReplayRecorder(replayPath.toFile(), "Delta interoperability");
        try (OutputStream out = Files.newOutputStream(path)) {
            for (var packet : fixtures()) {
                var event = new GuiGameEvent(ProtocolMethod.applyDelta, packet);
                replay.send(event);
                var frame = encoder.encodeToBuf(event, UnpooledByteBufAllocator.DEFAULT);
                try { frame.readBytes(out, frame.readableBytes()); } finally { frame.release(); }
                System.out.println(describe(packet));
            }
        } finally {
            replay.close();
        }
        if (replay.hasFailed()) throw new AssertionError("Delta replay write failed");
    }

    private static void verifyFrames(Path path) throws Exception {
        var decoder = new EmbeddedChannel(new CompatibleObjectDecoder(
                16 * 1024 * 1024, ClassResolvers.cacheDisabled(null)));
        try {
            decoder.writeInbound(Unpooled.wrappedBuffer(Files.readAllBytes(path)));
            for (var expected : fixtures()) {
                GuiGameEvent event = decoder.readInbound();
                if (event == null || event.getMethod() != ProtocolMethod.applyDelta
                        || event.getObjects().length != 1
                        || !(event.getObjects()[0] instanceof DeltaPacket packet)
                        || !describe(expected).equals(describe(packet))
                        || !java.util.Objects.equals(packet.getEvents(), expected.getEvents())) {
                    throw new AssertionError("Delta changed after Rust re-encoding");
                }
                if (packet.getSequenceNumber() == 4 || packet.getSequenceNumber() == 5) {
                    if (!List.copyOf(packet.getObjectDeltas().get(1).keySet())
                            .equals(List.of(TrackableProperty.Power, TrackableProperty.Name))) {
                        throw new AssertionError("Rust reordered the properties of an ordered update");
                    }
                }
                if (packet.getSequenceNumber() == 5) {
                    var shared = packet.getObjectDeltas().get(2);
                    if (packet.getNewObjects().get(3) != shared
                            || packet.getNewObjects().get(4) != shared) {
                        throw new AssertionError("Rust lost a property map shared across update maps");
                    }
                }
            }
            if (decoder.readInbound() != null) throw new AssertionError("unexpected delta packet");
        } finally {
            decoder.finishAndReleaseAll();
        }
    }

    public static void main(String[] args) throws Exception {
        if (args[0].equals("write")) writeFrames(Path.of(args[1]), Path.of(args[2]));
        else verifyFrames(Path.of(args[1]));
    }
}
