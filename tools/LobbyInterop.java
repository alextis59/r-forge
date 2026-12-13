package forge.gamemodes.net;

import forge.ai.AIOption;
import forge.deck.Deck;
import forge.gamemodes.match.LobbySlotType;
import forge.gamemodes.net.event.UpdateLobbyPlayerEvent;
import forge.util.LogSafe;
import io.netty.buffer.Unpooled;
import io.netty.buffer.UnpooledByteBufAllocator;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;
import java.util.Set;

public final class LobbyInterop {
    private static final int NAME_UNITS = 8;

    private static List<UpdateLobbyPlayerEvent> fixtures() {
        String shared = "Shared title";
        return List.of(
                UpdateLobbyPlayerEvent.create(LobbySlotType.OPEN, "龍\u009bAlice12345", 3, 4, 1, true, true,
                        Collections.emptySet(), "ai-profile"),
                UpdateLobbyPlayerEvent.isReadyUpdate(true),
                UpdateLobbyPlayerEvent.create(LobbySlotType.AI, "AI 1", 1, 2, 1, false, false,
                        EnumSet.allOf(AIOption.class), "A"),
                UpdateLobbyPlayerEvent.create(LobbySlotType.AI, "AI 2", 1, 2, 1, false, false,
                        Set.of(AIOption.USE_FULL_SIMULATION), "B"),
                UpdateLobbyPlayerEvent.setDeckSchemePlaneVanguard(shared, shared, shared, shared),
                UpdateLobbyPlayerEvent.teamUpdate(3),
                UpdateLobbyPlayerEvent.isReadyUpdate(false));
    }

    private static String describe(UpdateLobbyPlayerEvent event) {
        return String.join("|",
                String.valueOf(event.getType()), String.valueOf(event.getAiOptions()), String.valueOf(event.getAiProfile()),
                String.valueOf(LogSafe.forLog(event.getName())), Integer.toString(event.getAvatarIndex()),
                Integer.toString(event.getSleeveIndex()), Integer.toString(event.getTeam()),
                String.valueOf(event.getReady()), String.valueOf(event.getDevMode()), String.valueOf(event.getArchenemy()),
                String.valueOf(event.getAvatarVanguard()), String.valueOf(event.getDeckName()),
                String.valueOf(event.getPlanarDeckName()), String.valueOf(event.getSchemeDeckName()));
    }

    private static boolean normalize(UpdateLobbyPlayerEvent event) {
        boolean cleared = event.clearServerOwnedFields();
        event.setName(LogSafe.forDisplay(event.getName(), NAME_UNITS));
        return cleared;
    }

    private static void writeFrames(Path path) throws Exception {
        var encoder = new CompatibleObjectEncoder(null);
        try (OutputStream out = Files.newOutputStream(path)) {
            for (var event : fixtures()) {
                var frame = encoder.encodeToBuf(event, UnpooledByteBufAllocator.DEFAULT);
                try { frame.readBytes(out, frame.readableBytes()); } finally { frame.release(); }
                System.out.println("wire|" + describe(event));
                boolean cleared = normalize(event);
                System.out.println("remote|" + cleared + "|" + describe(event));
            }
            var deck = encoder.encodeToBuf(UpdateLobbyPlayerEvent.deckUpdate(new Deck("Empty list")),
                    UnpooledByteBufAllocator.DEFAULT);
            try { deck.readBytes(out, deck.readableBytes()); } finally { deck.release(); }
        }
    }

    private static void verifyFrames(Path path) throws Exception {
        var decoder = new EmbeddedChannel(new CompatibleObjectDecoder(
                16 * 1024 * 1024, ClassResolvers.cacheDisabled(null)));
        try {
            decoder.writeInbound(Unpooled.wrappedBuffer(Files.readAllBytes(path)));
            for (var expected : fixtures()) {
                UpdateLobbyPlayerEvent forwarded = decoder.readInbound();
                if (forwarded == null || !describe(expected).equals(describe(forwarded))) {
                    throw new AssertionError("lobby settings changed in transit");
                }
                normalize(expected);
                UpdateLobbyPlayerEvent authorized = decoder.readInbound();
                if (authorized == null || !describe(expected).equals(describe(authorized))) {
                    throw new AssertionError("remote lobby settings differ");
                }
            }
            if (decoder.readInbound() != null) throw new AssertionError("unexpected lobby update");
        } finally {
            decoder.finishAndReleaseAll();
        }
    }

    public static void main(String[] args) throws Exception {
        if (args[0].equals("write")) writeFrames(Path.of(args[1]));
        else verifyFrames(Path.of(args[1]));
    }
}
