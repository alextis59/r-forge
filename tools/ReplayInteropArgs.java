package forge.gamemodes.net;

import forge.game.card.CardView;
import forge.game.player.PlayerView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventCardTapped;
import forge.game.event.GameEventCardPhased;
import forge.game.event.GameEventCardSacrificed;
import forge.game.event.GameEventCardStatsChanged;
import forge.game.event.GameEventPlayerPriority;
import forge.game.event.GameEventTurnEnded;
import forge.trackable.TrackableProperty;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import forge.gamemodes.net.event.GuiGameEvent;
import forge.trackable.Tracker;
import forge.trackable.TrackableTypes;
import io.netty.buffer.Unpooled;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;

/** Generate real host references and apply them to a client tracker with the pinned codec. */
public final class ReplayInteropArgs {
    private static CardView eventCard(Tracker tracker, String name, String image) {
        CardView card = new CardView(7, tracker);
        card.set(TrackableProperty.Name, name);
        card.getCurrentState().set(TrackableProperty.Name, name);
        card.getCurrentState().set(TrackableProperty.ImageKey, image);
        return card;
    }

    public static void wrapped(String mode, Path directory) throws Exception {
        Tracker host = new Tracker();
        Tracker client = new Tracker();
        CardView old = eventCard(host, "Delver of Secrets", "c:Delver");
        CardView changed = eventCard(host, "Insectile Aberration", "c:Insectile");
        CardView onClient = eventCard(client, "Client's new view", "c:Client");
        GameEvent[] events = { new GameEventCardTapped(old, true), new GameEventCardTapped(old, false),
                new GameEventCardPhased(old, true), new GameEventCardSacrificed(old) };
        for (int i = 0; i < events.length; ++i) {
            host.putObj(TrackableTypes.CardViewType, 7, i == 1 ? changed : old);
            if (i >= 1) client.putObj(TrackableTypes.CardViewType, 7, onClient);
            Path file = directory.resolve("wrapped-" + i);
            if (mode.equals("wrap")) {
                var wrapped = (TrackableSerializer.WrappedEvent) TrackableSerializer.wrapEvents(List.of(events[i]), host).get(0);
                Files.write(file, wrapped.data());
            } else {
                var wrapped = new TrackableSerializer.WrappedEvent(Files.readAllBytes(file));
                GameEvent resolved = TrackableSerializer.unwrapEvents(List.of(wrapped), client).get(0);
                CardView view = switch (i) {
                    case 0, 1 -> {
                        GameEventCardTapped tapped = (GameEventCardTapped) resolved;
                        if (tapped.tapped() != (i == 0)) throw new AssertionError("incorrect tap state");
                        yield tapped.card();
                    }
                    case 2 -> {
                        GameEventCardPhased phased = (GameEventCardPhased) resolved;
                        if (!phased.phaseState()) throw new AssertionError("incorrect phase state");
                        yield phased.card();
                    }
                    case 3 -> ((GameEventCardSacrificed) resolved).card();
                    default -> throw new AssertionError();
                };
                if (i >= 2 ? view != onClient :
                        !view.getName().equals("Delver of Secrets") || !view.getCurrentState().getImageKey().equals("c:Delver"))
                    throw new AssertionError("wrong wrapped card snapshot");
            }
        }
        if (mode.equals("wrap")) {
            var player = installPlayer(host);
            writeWrapped(directory, "priority.stream",
                    new GameEventPlayerPriority(player, null, player), host);
            writeWrapped(directory, "redraw.stream", new GameEventCardStatsChanged(List.of(old), false), host);
            writeWrapped(directory, "turn-ended.stream", new GameEventTurnEnded(), host);
        } else {
            verifyBatches(directory, client);
        }
    }

    private static void writeWrapped(Path directory, String file, GameEvent event, Tracker host) throws Exception {
        var wrapped = (TrackableSerializer.WrappedEvent) TrackableSerializer.wrapEvents(List.of(event), host).get(0);
        Files.write(directory.resolve(file), wrapped.data());
    }

    private static void verifyBatches(Path directory, Tracker client) throws Exception {
        installPlayer(client);
        var expected = List.of(
                List.of(GameEventCardStatsChanged.class, GameEventPlayerPriority.class,
                        GameEventCardTapped.class, GameEventPlayerPriority.class),
                List.of(GameEventCardTapped.class, GameEventCardPhased.class),
                List.of(GameEventTurnEnded.class, GameEventCardSacrificed.class, GameEventPlayerPriority.class),
                List.of(GameEventCardStatsChanged.class));
        var decoder = new CompatibleObjectDecoder(16 * 1024 * 1024, ClassResolvers.cacheDisabled(null));
        decoder.setTracker(client);
        var channel = new EmbeddedChannel(decoder);
        try {
            channel.writeInbound(Unpooled.wrappedBuffer(Files.readAllBytes(directory.resolve("batched.wire"))));
            for (int i = 0; i < expected.size(); i++) {
                GuiGameEvent message = channel.readInbound();
                if (message == null || message.getId() != 41 + i
                        || message.getMethod() != ProtocolMethod.applyDelta
                        || !(message.getObjects()[0] instanceof DeltaPacket packet)
                        || packet.getSequenceNumber() != -1 || packet.hasChecksum()
                        || !packet.getObjectDeltas().isEmpty() || !packet.getNewObjects().isEmpty()) {
                    throw new AssertionError("incorrect events-only delta envelope");
                }
                var delivered = TrackableSerializer.unwrapEvents(packet.getEvents(), client);
                if (!expected.get(i).equals(delivered.stream().map(Object::getClass).toList())) {
                    throw new AssertionError("incorrect events-only batch " + i);
                }
            }
            if (channel.readInbound() != null) throw new AssertionError("unexpected extra event batch");
        } finally {
            channel.finishAndReleaseAll();
        }
        System.out.println("Java decoded four Rust event batches and verified their contents and order.");
    }

    public static GuiGameEvent card(Tracker host) {
        CardView card = new CardView(17, host);
        card.registerConsumer(0);
        return new GuiGameEvent(ProtocolMethod.setCard, card);
    }

    public static GuiGameEvent revealed(Tracker host) {
        CardView card = new CardView(17, host);
        card.registerConsumer(0);
        return new GuiGameEvent(ProtocolMethod.showRevealedCards, java.util.List.of(card));
    }

    public static GuiGameEvent player(Tracker host) {
        return new GuiGameEvent(ProtocolMethod.showManaPool, new PlayerView(1, host));
    }

    public static void verifyCard(GuiGameEvent message, Tracker client, boolean inList) throws Exception {
        CardView replacement = new CardView(17, client);
        client.putObj(TrackableTypes.CardViewType, 17, replacement);
        Object[] args = TrackableSerializer.decodeArgs(message.getEncodedObjects(), client);
        if (message.getMethod() != (inList ? ProtocolMethod.showRevealedCards : ProtocolMethod.setCard) || message.getObjects().length != 0
                || args.length != 1 || (inList ? !java.util.List.of(replacement).equals(args[0]) : args[0] != replacement)) {
            throw new AssertionError("deferred card did not resolve to the current view");
        }
    }

    public static PlayerView installPlayer(Tracker client) {
        PlayerView player = new PlayerView(1, client);
        client.putObj(TrackableTypes.PlayerViewType, 1, player);
        return player;
    }
}
