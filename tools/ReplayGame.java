package forge.gamemodes.replay;

import forge.ai.AITest;
import forge.ai.ComputerUtil;
import forge.game.Game;
import forge.game.GameView;
import forge.game.player.PlayerView;
import forge.game.card.CardView;
import forge.game.combat.Combat;
import forge.game.keyword.KeywordView;
import forge.game.event.GameEventCardDamaged;
import forge.game.event.GameEventCardChangeZone;
import forge.trackable.TrackableTypes;
import forge.game.card.Card;
import forge.game.event.GameEvent;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.gamemodes.net.CompatibleObjectDecoder;
import forge.gamemodes.net.DeltaPacket;
import forge.gamemodes.net.ProtocolMethod;
import forge.gamemodes.net.TrackableSerializer;
import forge.gamemodes.net.event.GuiGameEvent;
import forge.gui.control.GameEventForwarder;
import forge.trackable.TrackableCollection;
import forge.trackable.Tracker;
import io.netty.buffer.Unpooled;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import net.jpountz.lz4.LZ4BlockInputStream;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.util.*;

public final class ReplayGame extends AITest {
    private static final boolean KEYWORD_FIXTURE = Boolean.getBoolean("forge.replay.keywordFixture");
    private static final String DEFENDER = KEYWORD_FIXTURE ? "Aven Squire" : "Grizzly Bears";

    private record Setup(Game game, Player caster, Player opponent, Card spell) {}

    private Setup setup() {
        initializeModel();
        Game game = initAndCreateGame();
        Player caster = game.getPlayers().get(1);
        Player opponent = game.getPlayers().get(0);
        addCards("Mountain", 2, caster);
        var defender = addCard(DEFENDER, opponent);
        Card sweep = addCardToZone("Pyroclasm", caster, ZoneType.Hand);
        game.getAction().checkStateEffects(true);
        if (KEYWORD_FIXTURE && defender.getView().getCurrentState().getKeywords().size() < 2) {
            throw new AssertionError("keyword fixture needs a card with multiple keywords");
        }
        return new Setup(game, caster, opponent, sweep);
    }

    private void record(File file) throws Exception {
        var setup = setup();
        Game game = setup.game();
        Player caster = setup.caster();
        ReplayRecorder recorder = new ReplayRecorder(file, "Pyroclasm vs " + DEFENDER);
        RecordingGuiGame gui = new RecordingGuiGame(recorder);
        GameEventForwarder forwarder = new GameEventForwarder(gui);
        try {
            gui.setGameView(null);
            gui.setGameView(game.getView());
            gui.setForwarder(forwarder);
            game.subscribeToEvents(forwarder);
            gui.openView(new TrackableCollection<>(List.of(caster.getView())));
            SpellAbility cast = setup.spell().getSpellAbilities().get(0);
            cast.setActivatingPlayer(caster);
            if (!ComputerUtil.playStack(cast, caster, game)) throw new AssertionError("cast failed");
            playUntilStackClear(game);
            game.getPhaseHandler().mainLoopStep();
            forwarder.flush();
            if (setup.opponent().getCardsIn(ZoneType.Graveyard).stream().noneMatch(c -> c.getName().equals(DEFENDER)))
                throw new AssertionError("damage did not kill " + DEFENDER);
        } finally {
            gui.shutdownForwarder();
            recorder.close();
        }
        if (recorder.hasFailed()) throw new AssertionError("recording failed");
    }

    private void recordSnapshots(File file) throws Exception {
        var setup = setup();
        var game = setup.game();
        var caster = setup.caster();
        var opponent = setup.opponent();
        var recorder = new ReplayRecorder(file, "Match snapshots");
        try {
            snapshot(recorder, game, 0);
            var cast = setup.spell().getSpellAbilities().get(0);
            cast.setActivatingPlayer(caster);
            if (!ComputerUtil.playStack(cast, caster, game)) throw new AssertionError("cast failed");
            snapshot(recorder, game, 1);
            playUntilStackClear(game);
            game.getPhaseHandler().mainLoopStep();
            if (opponent.getCardsIn(ZoneType.Graveyard).stream().noneMatch(c -> c.getName().equals(DEFENDER))) {
                throw new AssertionError("damage did not kill " + DEFENDER);
            }
            snapshot(recorder, game, 2);

            var attacker = addCard("Runeclaw Bear", caster);
            var blocker = addCard("Llanowar Elves", opponent);
            opponent.setLife(17, null);
            snapshot(recorder, game, 3);

            var combat = new Combat(caster);
            game.getPhaseHandler().setCombat(combat);
            combat.addAttacker(attacker, opponent);
            game.updateCombatForView();
            snapshot(recorder, game, 4);
            combat.addBlocker(attacker, blocker);
            combat.setBlocked(attacker, true);
            game.updateCombatForView();
            snapshot(recorder, game, 5);
            game.getPhaseHandler().setCombat(null);
            game.updateCombatForView();
            snapshot(recorder, game, 6);
            snapshot(recorder, game, 7);
        } finally {
            recorder.close();
        }
        if (recorder.hasFailed()) throw new AssertionError("snapshot recording failed");
    }

    private static void snapshot(ReplayRecorder recorder, Game game, long sequence) {
        recorder.send(new GuiGameEvent(ProtocolMethod.setGameView, game.getView(), sequence));
    }

    private static byte[] unpack(byte[] data) throws IOException {
        try (var in = new LZ4BlockInputStream(new ByteArrayInputStream(data))) { return in.readAllBytes(); }
    }

    private GuiGameEvent decodeGui(EmbeddedChannel channel, byte[] payload) {
        channel.writeInbound(Unpooled.buffer(payload.length + 4).writeInt(payload.length).writeBytes(payload));
        return channel.readInbound();
    }

    private record CardSummary(int id, String name, int owner, int controller, String image,
                               String type, String mana, List<KeywordView> keywords) {}
    private record ZoneSummary(ZoneType zone, List<CardSummary> cards) {}
    private record PlayerSummary(int id, String name, int life, List<ZoneSummary> zones) {}

    private static int checkPlayer(PlayerView view, Map<Integer, PlayerView> players) {
        if (view == null) return -1;
        if (players.get(view.getId()) != view) {
            throw new AssertionError("card reference did not resolve to the player's full view");
        }
        return view.getId();
    }

    private static List<?> describeSnapshot(GuiGameEvent event) {
        var args = event.getObjects();
        if (event.getMethod() != ProtocolMethod.setGameView || args.length != 2 || !(args[1] instanceof Long)) {
            throw new AssertionError("incorrect game snapshot envelope");
        }
        if (args[0] == null) return Arrays.asList(event.getId(), null, args[1]);
        var view = (GameView) args[0];
        Map<Integer, PlayerView> indexed = new HashMap<>();
        for (PlayerView player : view.getPlayers()) {
            indexed.put(player.getId(), player);
        }
        var players = new ArrayList<PlayerSummary>();
        for (PlayerView player : view.getPlayers()) {
            var zones = new ArrayList<ZoneSummary>();
            for (ZoneType zone : ZoneType.values()) {
                var cards = new ArrayList<CardSummary>();
                for (CardView card : player.getCards(zone)) {
                    var state = card.getCurrentState();
                    if (state.getCard() != card) {
                        throw new AssertionError("card state lost its owning view");
                    }
                    cards.add(new CardSummary(card.getId(), card.getName(), checkPlayer(card.getOwner(), indexed),
                            checkPlayer(card.getController(), indexed), state.getTrackableImageKey(),
                            Objects.toString(state.getType(), null), Objects.toString(state.getManaCost(), null),
                            List.copyOf(state.getKeywords().getValues())));
                }
                zones.add(new ZoneSummary(zone, cards));
            }
            players.add(new PlayerSummary(player.getId(), player.getName(), player.getLife(), zones));
        }
        return Arrays.asList(event.getId(), args[1], view.getId(), view.getTitle(), view.getGameType(),
                view.getTurn(), view.getPhase(), players);
    }

    private void verify(File original, File rewritten, boolean rebuildSnapshots) throws Exception {
        initializeModel();
        var decoder = new CompatibleObjectDecoder(64 * 1024 * 1024, ClassResolvers.cacheDisabled(null));
        Tracker tracker = new Tracker();
        decoder.setTracker(tracker);
        var channel = new EmbeddedChannel(decoder);
        var originalChannel = new EmbeddedChannel(
                new CompatibleObjectDecoder(64 * 1024 * 1024, ClassResolvers.cacheDisabled(null)));
        int frames = 0, deltas = 0, snapshots = 0;
        boolean lethalDamage = false, died = false;
        Set<ProtocolMethod> methods = new HashSet<>();
        List<String> kinds = new ArrayList<>();
        try (ReplayReader a = ReplayReader.open(original); ReplayReader b = ReplayReader.open(rewritten)) {
            if (!a.getTitle().equals(b.getTitle())) throw new AssertionError("different game title");
            while (a.next()) {
                if (!b.next() || a.getTimeMs() != b.getTimeMs()) {
                    throw new AssertionError("frame count or timestamp changed at frame " + frames);
                }
                GuiGameEvent event = decodeGui(channel, b.getPayload());
                if (rebuildSnapshots && event.getMethod() == ProtocolMethod.setGameView) {
                    var expected = decodeGui(originalChannel, a.getPayload());
                    if (!describeSnapshot(expected).equals(describeSnapshot(event))) {
                        throw new AssertionError("decoded snapshot changed at frame " + frames);
                    }
                    snapshots++;
                } else if (!Arrays.equals(unpack(a.getPayload()), unpack(b.getPayload()))) {
                    throw new AssertionError("serialized game changed at frame " + frames);
                }
                methods.add(event.getMethod());
                if (event.getMethod() == ProtocolMethod.setGameView && event.getObjects()[0] instanceof GameView game) {
                    for (PlayerView player : game.getPlayers()) {
                        tracker.putObj(TrackableTypes.PlayerViewType, player.getId(), player);
                        for (ZoneType zone : ZoneType.values())
                            for (CardView card : player.getCards(zone))
                                tracker.putObj(TrackableTypes.CardViewType, card.getId(), card);
                    }
                }
                if (event.getMethod() == ProtocolMethod.applyDelta) {
                    DeltaPacket packet = (DeltaPacket) event.getObjects()[0];
                    if (packet.hasEvents()) {
                        for (GameEvent e : TrackableSerializer.unwrapEvents(packet.getEvents(), tracker)) {
                            kinds.add(e.getClass().getSimpleName());
                            if (e instanceof GameEventCardDamaged d && d.amount() == 2 && "Pyroclasm".equals(d.source().getName()) && DEFENDER.equals(d.card().getName())) lethalDamage = true;
                            if (e instanceof GameEventCardChangeZone z && DEFENDER.equals(z.card().getName()) && z.from().zoneType() == ZoneType.Battlefield && z.to().zoneType() == ZoneType.Graveyard) died = true;
                        }
                    }
                    deltas++;
                }
                frames++;
            }
            if (b.next() || !methods.contains(ProtocolMethod.openView) || deltas < 2) throw new AssertionError(methods);
            int cast = kinds.indexOf("GameEventSpellAbilityCast");
            int damage = kinds.indexOf("GameEventCardDamaged");
            int resolve = kinds.indexOf("GameEventSpellResolved");
            if (cast < 0 || damage <= cast || resolve <= cast || !lethalDamage || !died)
                throw new AssertionError(kinds);
        } finally {
            originalChannel.finishAndReleaseAll();
            channel.finishAndReleaseAll();
        }
        if (rebuildSnapshots) {
            if (snapshots == 0) throw new AssertionError("no original snapshots were checked");
            System.out.printf("Java verified %d rebuilt match snapshots, including player and card links.%n", snapshots);
        }
        System.out.printf("Rust re-encoded %d real game messages. Java recovered %d deltas and %d events including casting, lethal damage and resolution.%n", frames, deltas, kinds.size());
    }

    public static void main(String[] args) throws Exception {
        var game = new ReplayGame();
        switch (args[0]) {
            case "record" -> game.record(new File(args[1]));
            case "record-snapshots" -> game.recordSnapshots(new File(args[1]));
            case "verify", "verify-snapshots" ->
                    game.verify(new File(args[1]), new File(args[2]), args[0].equals("verify-snapshots"));
            default -> throw new IllegalArgumentException(args[0]);
        }
    }
}
