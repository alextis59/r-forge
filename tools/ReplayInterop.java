package forge.gamemodes.replay;

import forge.gamemodes.net.ChatMessage.MessageType;
import forge.gamemodes.net.CompatibleObjectDecoder;
import forge.gamemodes.net.CompatibleObjectEncoder;
import forge.gamemodes.net.ProtocolMethod;
import forge.gamemodes.net.ReplayInteropArgs;
import forge.gamemodes.net.DeltaPacket;
import forge.game.player.PlayerView;
import forge.trackable.Tracker;
import forge.util.LogSafe;
import forge.gamemodes.net.event.*;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import io.netty.buffer.UnpooledByteBufAllocator;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import java.io.*;
import java.util.Arrays;
import java.util.List;

public final class ReplayInterop {
    private static final String TITLE = "Zoë\0🃏 vs 龍";
    private static final String SHARED = "même\0🃏";
    private static final String LONG = "島🃏 forêt\n".repeat(9000);

    private static List<NetEvent> events(Tracker host) {
        return List.of(new HeartbeatEvent(), new LoginEvent("André", -4, 17, "2.0.16", true),
                new MessageEvent(SHARED, SHARED), new SeatLostEvent(),
                MessageEvent.warning(LONG), new LogoutEvent(null),
                new DraftSeatPickedEvent(3, new int[] {0, 3, 0, 2, 1, 0}),
                new LogoutEvent("lone" + (char)0xd800),
                new GuiGameEvent(ProtocolMethod.showErrorDialog, SHARED, SHARED),
                new GuiGameEvent(ProtocolMethod.showCombat),
                ReplayInteropArgs.card(host), ReplayInteropArgs.player(host), ReplayInteropArgs.revealed(host));
    }

    private static void require(boolean valid) {
        if (!valid) throw new AssertionError("Replay contents differ");
    }

    private static void verify(int index, Object event, Tracker client, PlayerView player) throws Exception {
        switch (index) {
            case 0 -> require(event instanceof HeartbeatEvent);
            case 1 -> {
                LoginEvent e = (LoginEvent) event;
                require(e.getUsername().equals("André") && e.getVersion().equals("2.0.16")
                        && e.getAvatarIndex() == -4 && e.getSleeveIndex() == 17 && e.isLibgdx());
            }
            case 2 -> {
                MessageEvent e = (MessageEvent) event;
                require(SHARED.equals(e.getMessage()) && SHARED.equals(e.getSource()) && e.getType() == MessageType.PLAYER);
            }
            case 3 -> require(event instanceof SeatLostEvent);
            case 4 -> {
                MessageEvent e = (MessageEvent) event;
                require(LONG.equals(e.getMessage()) && e.getSource() == null && e.getType() == MessageType.WARNING);
            }
            case 5 -> require(((LogoutEvent) event).getUsername() == null);
            case 6 -> {
                DraftSeatPickedEvent e = (DraftSeatPickedEvent) event;
                require(e.getSeatIndex() == 3 && Arrays.equals(e.getSeatQueueDepths(), new int[] {0, 3, 0, 2, 1, 0}));
            }
            case 7 -> require(("lone" + (char)0xd800).equals(((LogoutEvent) event).getUsername()));
            case 8 -> {
                GuiGameEvent e = (GuiGameEvent) event;
                require(e.getMethod() == ProtocolMethod.showErrorDialog && Arrays.equals(e.getObjects(), new Object[]{SHARED, SHARED}));
            }
            case 9 -> {
                GuiGameEvent e = (GuiGameEvent) event;
                require(e.getMethod() == ProtocolMethod.showCombat && e.getObjects().length == 0);
            }
            case 10 -> ReplayInteropArgs.verifyCard((GuiGameEvent) event, client, false);
            case 11 -> {
                GuiGameEvent e = (GuiGameEvent) event;
                require(e.getMethod() == ProtocolMethod.showManaPool && e.getEncodedObjects() == null
                        && e.getObjects().length == 1 && e.getObjects()[0] == player);
            }
            case 12 -> ReplayInteropArgs.verifyCard((GuiGameEvent) event, client, true);
            case 13 -> {
                GuiGameEvent e = (GuiGameEvent) event;
                require(e.getMethod() == ProtocolMethod.applyDelta && e.getObjects().length == 1);
                DeltaPacket packet = (DeltaPacket) e.getObjects()[0];
                require(packet.getSequenceNumber() == 73L && packet.getChecksum() == 99);
            }
            default -> throw new AssertionError("Unexpected event " + index);
        }
    }

    private static void benchmark() throws Exception {
        NetEvent[] workload = { new HeartbeatEvent(), new LoginEvent("André", -4, 17, "2.0.16", true),
                new MessageEvent(SHARED, SHARED), new SeatLostEvent(),
                new DraftSeatPickedEvent(3, new int[] {0, 3, 0, 2, 1, 0}) };
        CompatibleObjectEncoder encoder = new CompatibleObjectEncoder(null);
        EmbeddedChannel channel = new EmbeddedChannel(new CompatibleObjectDecoder(16 * 1024 * 1024, ClassResolvers.cacheDisabled(null)));
        long[] times = new long[7];
        for (int round = -2; round < times.length; round++) {
            long start = System.nanoTime();
            for (int i = 0; i < 1000; i++) {
                int kind = i % workload.length;
                ByteBuf frame = encoder.encodeToBuf(workload[kind], UnpooledByteBufAllocator.DEFAULT);
                channel.writeInbound(frame);
                verify(kind == 4 ? 6 : kind, channel.readInbound(), null, null);
            }
            if (round >= 0) times[round] = System.nanoTime() - start;
        }
        channel.finishAndReleaseAll();
        Arrays.sort(times);
        System.out.printf(java.util.Locale.ROOT, "Java median for 1000 wire round trips: %.3f ms%n", times[3] / 1e6);
    }

    private static String hexUnits(String text) {
        if (text == null) return "-";
        StringBuilder result = new StringBuilder();
        for (int i = 0; i < text.length(); i++) {
            result.append(String.format(java.util.Locale.ROOT, "%04x", (int) text.charAt(i)));
        }
        return result.toString();
    }

    private static void verifyRemoteText() {
        var controls = new StringBuilder();
        for (int unit = 0; unit <= 0x9f; unit++) controls.append((char) unit);
        String[] cases = {null, "", controls.toString(), "龍\t café 🧪", "a" + (char) 0xd800 + "b",
                "b" + (char) 0xdc00 + "a", "x".repeat(511) + "🧪b", "Først\nSecond\rLine"};
        int[] limits = {0, 1, 2, 6, 8, 24, 100, LogSafe.DEFAULT_MAX_LENGTH, 515};
        for (String value : cases) {
            for (int limit : limits) {
                System.out.printf("%d\t%s\t%s\t%s%n", limit, hexUnits(value),
                        hexUnits(LogSafe.forLog(value, limit)), hexUnits(LogSafe.forDisplay(value, limit)));
            }
        }
    }

    public static void main(String[] args) throws Exception {
        if (args[0].equals("text")) {
            verifyRemoteText();
            return;
        }
        if (args[0].equals("bench")) { benchmark(); return; }
        if (args[0].equals("wrap") || args[0].equals("unwrap")) {
            ReplayInteropArgs.wrapped(args[0], java.nio.file.Path.of(args[1]));
            return;
        }
        if (args[0].equals("methods")) {
            for (ProtocolMethod m : ProtocolMethod.values()) System.out.println(m.name());
            return;
        }
        File replay = new File(args[1]);
        if (args[0].equals("write")) {
            ReplayRecorder recorder = new ReplayRecorder(replay, TITLE);
            CompatibleObjectEncoder encoder = new CompatibleObjectEncoder(null);
            Tracker host = new Tracker();
            recorder.setCodecTracker(host, 0);
            encoder.setTracker(host);
            encoder.setConsumerId(0);
            try (OutputStream wire = new BufferedOutputStream(new FileOutputStream(args[2]))) {
                for (NetEvent e : events(host)) {
                    recorder.send(e);
                    ByteBuf frame = encoder.encodeToBuf(e, UnpooledByteBufAllocator.DEFAULT);
                    try { frame.readBytes(wire, frame.readableBytes()); } finally { frame.release(); }
                }
                recorder.send(new GuiGameEvent(ProtocolMethod.applyDelta, new DeltaPacket(73L, null, null, 99, new int[]{1, 5})));
            }
            recorder.close();
            require(!recorder.hasFailed());
            return;
        }
        Tracker client = new Tracker();
        PlayerView player = ReplayInteropArgs.installPlayer(client);
        CompatibleObjectDecoder decoder = new CompatibleObjectDecoder(16 * 1024 * 1024, ClassResolvers.cacheDisabled(null));
        decoder.setTracker(client);
        EmbeddedChannel channel = new EmbeddedChannel(decoder);
        int count = 0;
        try (ReplayReader reader = ReplayReader.open(replay)) {
            require(TITLE.equals(reader.getTitle()));
            int last = -1;
            while (reader.next()) {
                require(reader.getTimeMs() >= last);
                last = reader.getTimeMs();
                byte[] payload = reader.getPayload();
                channel.writeInbound(Unpooled.buffer(payload.length + 4).writeInt(payload.length).writeBytes(payload));
                verify(count++, channel.readInbound(), client, player);
            }
        }
        require(count == Integer.parseInt(args[3]));
        require(channel.readInbound() == null);
        byte[] wire = java.nio.file.Files.readAllBytes(new File(args[2]).toPath());
        channel.writeInbound(Unpooled.wrappedBuffer(wire));
        for (int i = 0; i < 13; ++i) verify(i, channel.readInbound(), client, player);
        require(channel.readInbound() == null);
        channel.finishAndReleaseAll();
    }
}
