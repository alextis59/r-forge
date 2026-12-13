package forge.gamemodes.replay;

import forge.ai.AITest;
import forge.game.GameView;
import forge.game.card.CardView;
import forge.game.event.GameEvent;
import forge.game.player.PlayerView;
import forge.game.zone.ZoneType;
import forge.gamemodes.net.CompatibleObjectDecoder;
import forge.gamemodes.net.DeltaPacket;
import forge.gamemodes.net.NetworkChecksumUtil;
import forge.gamemodes.net.ProtocolMethod;
import forge.gamemodes.net.event.GuiGameEvent;
import forge.net.HeadlessNetworkGuiGame;
import forge.trackable.Tracker;
import forge.trackable.TrackableProperty;
import forge.trackable.TrackableTypes;
import io.netty.buffer.Unpooled;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.StringJoiner;

/** Applies the recorded packets through Forge's headless client. */
public final class ReplayDeltaState extends AITest {
    private enum Mode { TRACE, NATIVE_UPDATE, SNAPSHOT_STATES, DERIVED_DELTAS }
    private static final List<ZoneType> ZONES = List.of(ZoneType.Hand, ZoneType.Battlefield, ZoneType.Graveyard);
    private static final List<List<TrackableProperty>> SAMPLES = List.of(
            List.of(),
            List.of(TrackableProperty.Life, TrackableProperty.Turn, TrackableProperty.Phase),
            List.of(TrackableProperty.Name, TrackableProperty.Owner, TrackableProperty.Controller,
                    TrackableProperty.Players, TrackableProperty.Hand, TrackableProperty.Battlefield,
                    TrackableProperty.Graveyard, TrackableProperty.Stack),
            List.of(TrackableProperty.Life, TrackableProperty.Name, TrackableProperty.Tapped,
                    TrackableProperty.Power, TrackableProperty.Toughness, TrackableProperty.Zone,
                    TrackableProperty.Phase, TrackableProperty.Life),
            List.of(TrackableProperty.Colors, TrackableProperty.Type, TrackableProperty.ManaCost,
                    TrackableProperty.Mana),
            List.of(TrackableProperty.Keywords));

    private static final class Receiver extends HeadlessNetworkGuiGame {
        private final List<String> events = new ArrayList<>();

        @Override
        public void handleGameEvents(List<GameEvent> events) {
            for (var event : events) {
                this.events.add(event.getClass().getName());
            }
        }
    }

    private static void install(GameView view, Tracker tracker) {
        view.setTracker(tracker);
        for (PlayerView player : view.getPlayers()) {
            player.setTracker(tracker);
            tracker.putObj(TrackableTypes.PlayerViewType, player.getId(), player);
            for (ZoneType zone : ZoneType.values()) {
                for (CardView card : player.getCards(zone)) {
                    card.setTracker(tracker);
                    tracker.putObj(TrackableTypes.CardViewType, card.getId(), card);
                }
            }
        }
        for (var item : view.getStack()) {
            item.setTracker(tracker);
            tracker.putObj(TrackableTypes.StackItemViewType, item.getId(), item);
        }
    }

    private static String card(CardView card) {
        var state = card.getCurrentState().getProps();
        int controller = card.getController() == null ? -1 : card.getController().getId();
        return card.getId() + ":" + card.getName() + ":" + card.isTapped()
                + ":" + (card.getZone() == null ? "-" : card.getZone().name())
                + ":" + controller + ":" + state.getOrDefault(TrackableProperty.Power, 0)
                + "/" + state.getOrDefault(TrackableProperty.Toughness, 0);
    }

    private static String state(GameView view, long sequence, List<String> events) {
        var playerRows = new StringJoiner(";");
        for (PlayerView player : view.getPlayers()) {
            var zones = new StringJoiner("/");
            for (ZoneType zone : ZONES) {
                var cards = new StringJoiner(",");
                for (CardView card : player.getCards(zone)) {
                    cards.add(card(card));
                }
                zones.add(zone.name() + "=" + cards);
            }
            playerRows.add(player.getId() + "[" + player.getLife() + ":" + zones + "]");
        }
        var stack = new StringJoiner(",");
        for (var item : view.getStack()) {
            stack.add(Integer.toString(item.getId()));
        }
        String phase = view.getPhase() == null ? "-" : view.getPhase().name();
        return sequence + "|" + view.getTurn() + "|" + phase + "|" + stack
                + "|" + playerRows + "|" + String.join(",", events);
    }

    private static List<Integer> ids(Iterable<CardView> cards) {
        var ids = new ArrayList<Integer>();
        if (cards != null) for (var card : cards) ids.add(card.getId());
        return ids;
    }

    private static void viewLinks(GameView view, long sequence) {
        var stack = new StringJoiner(";");
        for (var item : view.getStack()) {
            var source = item.getSourceCard();
            var player = item.getActivatingPlayer();
            stack.add(item.getId() + ":" + (source == null ? "-" : card(source))
                    + ":" + (player == null ? -1 : player.getId()));
        }
        System.out.printf("STACK %d|%s%n", sequence, stack);

        var rows = new ArrayList<String>();
        var combat = view.getCombat();
        if (combat != null) for (var attacker : combat.getAttackers()) {
            var defender = combat.getDefender(attacker);
            rows.add(attacker.getId() + ":" + (defender instanceof CardView ? "card" : "player")
                    + defender.getId() + ":" + ids(combat.getBlockers(attacker))
                    + ":" + ids(combat.getPlannedBlockers(attacker)));
        }
        rows.sort(String::compareTo);
        System.out.printf("COMBAT %d|%s%n", sequence, String.join(";", rows));
    }

    private static void checksums(GameView view, int packetIndex) {
        NetworkChecksumUtil.setStableChecksum(false);
        for (var sample : SAMPLES) {
            int[] ordinals = sample.stream().mapToInt(Enum::ordinal).toArray();
            var selection = new StringJoiner(",");
            Arrays.stream(ordinals).forEach(ordinal -> selection.add(Integer.toString(ordinal)));
            int checksum = NetworkChecksumUtil.computeSampledChecksum(view, ordinals, null);
            System.out.printf("CHECKSUM %d|%s|%d%n", packetIndex, selection, checksum);
        }
        NetworkChecksumUtil.setStableChecksum(true);
        int stable = NetworkChecksumUtil.computeSampledChecksum(view, new int[0], null);
        System.out.printf("CHECKSUM %d|stable|%d%n", packetIndex, stable);
    }

    private static void verifyNativeUpdate(GameView view, DeltaPacket delta, int priorTurn) {
        var player = view.getPlayers().get(0);
        CardView created = null;
        for (var card : player.getCards(ZoneType.Battlefield)) {
            if (card.getId() == 15000) created = card;
        }
        if (created == null || !created.getName().equals("Native fixture")
                || created.getOwner() != player || created.getController() != player
                || created.getZone() != ZoneType.Battlefield
                || player.getLife() != 11 || view.getTurn() != priorTurn + 1
                || delta.getNewObjects().size() != 2 || delta.getObjectDeltas().size() != 2) {
            throw new AssertionError("incorrect state from the Rust-authored update");
        }
        var properties = created.getCurrentState().getProps();
        if (!Integer.valueOf(4).equals(properties.get(TrackableProperty.Power))
                || !Integer.valueOf(5).equals(properties.get(TrackableProperty.Toughness))) {
            throw new AssertionError("incorrect card state from the Rust-authored update");
        }
        NetworkChecksumUtil.setStableChecksum(true);
        if (!delta.hasChecksum() || delta.getChecksumProperties().length != 0
                || delta.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                        view, delta.getChecksumProperties(), null)) {
            throw new AssertionError("incorrect stable checksum from the Rust-authored update");
        }
        System.out.println("Java applied the Rust-authored update and verified the new card and stable checksum.");
    }

    private void run(File input, Mode mode) throws Exception {
        initializeModel();
        var decoder = new CompatibleObjectDecoder(64 * 1024 * 1024, ClassResolvers.cacheDisabled(null));
        var channel = new EmbeddedChannel(decoder);
        var receiver = new Receiver();
        int applied = 0;
        boolean foundNative = false;
        try (ReplayReader replay = ReplayReader.open(input)) {
            while (replay.next()) {
                byte[] payload = replay.getPayload();
                channel.writeInbound(Unpooled.buffer(payload.length + 4).writeInt(payload.length).writeBytes(payload));
                GuiGameEvent call = channel.readInbound();
                if (call.getMethod() == ProtocolMethod.setGameView) {
                    var view = (GameView) call.getObjects()[0];
                    if (mode == Mode.SNAPSHOT_STATES) {
                        long sequence = (long) call.getObjects()[1];
                        if (sequence == 0) continue;
                        System.out.println("STATE " + state(view, sequence, List.of()));
                        viewLinks(view, sequence);
                        checksums(view, applied++);
                        continue;
                    }
                    if (mode == Mode.DERIVED_DELTAS && ((long) call.getObjects()[1]) != 0) {
                        throw new AssertionError("the receiver must reconstruct each later view from its delta");
                    }
                    var tracker = new Tracker();
                    install(view, tracker);
                    decoder.setTracker(tracker);
                    receiver.setGameView(view);
                } else if (call.getMethod() == ProtocolMethod.applyDelta) {
                    var delta = (DeltaPacket) call.getObjects()[0];
                    receiver.events.clear();
                    int priorTurn = receiver.getGameView().getTurn();
                    receiver.applyDelta(delta);
                    if (mode == Mode.NATIVE_UPDATE && call.getId() == 999) {
                        verifyNativeUpdate(receiver.getGameView(), delta, priorTurn);
                        foundNative = true;
                    }
                    long sequence = delta.getSequenceNumber();
                    System.out.println("STATE " + state(receiver.getGameView(), sequence, receiver.events));
                    if (mode == Mode.DERIVED_DELTAS) {
                        NetworkChecksumUtil.setStableChecksum((sequence % 2) != 0);
                        if (!delta.hasChecksum() || delta.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                                receiver.getGameView(), delta.getChecksumProperties(), null)) {
                            throw new AssertionError("generated checksum failed at sequence " + sequence);
                        }
                        viewLinks(receiver.getGameView(), sequence);
                    }
                    checksums(receiver.getGameView(), applied);
                    applied++;
                }
            }
        } finally {
            channel.finishAndReleaseAll();
        }
        if (applied == 0) throw new AssertionError("no deltas in the recording");
        if (mode == Mode.NATIVE_UPDATE && !foundNative) throw new AssertionError("missing Rust-authored update");
    }

    public static void main(String[] args) throws Exception {
        Mode mode = switch (args.length == 1 ? "" : args[1]) {
            case "" -> Mode.TRACE;
            case "--native-update" -> Mode.NATIVE_UPDATE;
            case "--snapshots" -> Mode.SNAPSHOT_STATES;
            case "--derived-deltas" -> Mode.DERIVED_DELTAS;
            default -> throw new IllegalArgumentException(args[1]);
        };
        new ReplayDeltaState().run(new File(args[0]), mode);
    }
}
