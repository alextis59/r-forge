package forge.net;

import com.google.common.collect.HashMultiset;
import forge.game.GameRules;
import forge.game.GameType;
import forge.game.GameView;
import forge.game.Match;
import forge.game.card.CardView;
import forge.game.card.CounterEnumType;
import forge.game.card.CounterType;
import forge.game.combat.CombatView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventCardTapped;
import forge.game.keyword.DefaultKeywordView;
import forge.game.keyword.Keyword;
import forge.game.keyword.KeywordCollectionView;
import forge.game.phase.PhaseType;
import forge.game.player.PlayerView;
import forge.game.spellability.SpellAbilityView;
import forge.game.spellability.StackItemView;
import forge.game.zone.ZoneType;
import forge.gamemodes.match.Selection;
import forge.gamemodes.net.CompatibleObjectDecoder;
import forge.gamemodes.net.CompatibleObjectEncoder;
import forge.gamemodes.net.DeltaPacket;
import forge.gamemodes.net.NetworkChecksumUtil;
import forge.gamemodes.net.ProtocolMethod;
import forge.gamemodes.net.event.GuiGameEvent;
import forge.gamemodes.net.event.LobbyUpdateEvent;
import forge.gamemodes.net.event.LoginEvent;
import forge.gamemodes.net.event.ReplyEvent;
import forge.gamemodes.net.event.SeatLostEvent;
import forge.gamemodes.net.server.RemoteClient;
import forge.gamemodes.net.server.ServerGameLobby;
import forge.gui.card.CardDetailUtil;
import forge.trackable.TrackableCollection;
import forge.trackable.TrackableProperty;
import forge.trackable.TrackableTypes;
import forge.trackable.Tracker;
import io.netty.buffer.Unpooled;
import io.netty.buffer.UnpooledByteBufAllocator;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.OutputStream;
import java.io.Serializable;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;

public final class ClientInterop {
    private static EmbeddedChannel reader() {
        return new EmbeddedChannel(new CompatibleObjectDecoder(
                16 * 1024 * 1024, ClassResolvers.cacheDisabled(null)));
    }

    private static byte[] encode(Serializable event) throws Exception {
        return encode(event, null);
    }

    private static byte[] encode(Serializable event, Tracker tracker) throws Exception {
        var encoder = new CompatibleObjectEncoder(null);
        encoder.setTracker(tracker);
        var frame = encoder.encodeToBuf(event, UnpooledByteBufAllocator.DEFAULT);
        try {
            byte[] data = new byte[frame.readableBytes()];
            frame.readBytes(data);
            return data;
        } finally {
            frame.release();
        }
    }

    private static <T> T decode(byte[] frame) {
        var channel = reader();
        try {
            channel.writeInbound(Unpooled.wrappedBuffer(frame));
            return channel.readInbound();
        } finally {
            channel.finishAndReleaseAll();
        }
    }

    private static Object readEvent(Socket peer) throws Exception {
        return readEvent(peer, null);
    }

    private static Object readEvent(Socket peer, Tracker tracker) throws Exception {
        peer.setSoTimeout(5000);
        var input = new DataInputStream(peer.getInputStream());
        int count = input.readInt();
        if (count < 4 || count > 16 * 1024 * 1024) throw new AssertionError("invalid client frame size");
        byte[] data = input.readNBytes(count);
        if (data.length != count) throw new AssertionError("short client frame");
        var channel = reader();
        try {
            channel.pipeline().get(CompatibleObjectDecoder.class).setTracker(tracker);
            channel.writeInbound(Unpooled.buffer(count + 4).writeInt(count).writeBytes(data));
            return channel.readInbound();
        } finally {
            channel.finishAndReleaseAll();
        }
    }

    private static void readLogin(Socket peer) throws Exception {
        if (!(readEvent(peer) instanceof LoginEvent login)
                || !login.getUsername().equals("Fixture player")
                || !login.getVersion().equals("2.0.16")) {
            throw new AssertionError("incorrect login");
        }
    }

    private static long disconnectNativeSeat(int port, LoginEvent original, boolean atPriority) throws Exception {
        long disconnectedAt = 0;
        boolean prompted = false;
        try (var first = new Socket("127.0.0.1", port)) {
            first.getOutputStream().write(encode(original));
            if (!atPriority) first.shutdownOutput();
            if (!(readEvent(first) instanceof GuiGameEvent initial) || initial.getMethod() != ProtocolMethod.setGameView
                    || !Long.valueOf(0).equals(initial.getObjects()[1])
                    || !(readEvent(first) instanceof GuiGameEvent open) || open.getMethod() != ProtocolMethod.openView) {
                throw new AssertionError("the original peer did not open its seat and disconnect");
            }
            try {
                while (true) {
                    if (!(readEvent(first) instanceof GuiGameEvent call)) throw new AssertionError("expected a match update");
                    if (atPriority && !prompted && call.getMethod() == ProtocolMethod.showPromptMessage) {
                        prompted = true;
                        first.shutdownOutput();
                    } else if (call.getMethod() != ProtocolMethod.updateButtons || !prompted) {
                        if (call.getMethod() != ProtocolMethod.applyDelta || !(call.getObjects()[0] instanceof DeltaPacket delta)
                                || delta.getSequenceNumber() != ++disconnectedAt)
                            throw new AssertionError("unexpected message before the disconnect");
                    }
                }
            } catch (EOFException expected) {
                // A phase might finish between the login and the FIN reaching the host.
            }
        }
        if (atPriority && !prompted) throw new AssertionError("the initial remote prompt was not received");
        try (var unrelated = new Socket("127.0.0.1", port)) {
            unrelated.getOutputStream().write(encode(new LoginEvent("Another player", 0, 0, "2.0.16", false)));
            if (!(readEvent(unrelated) instanceof SeatLostEvent)) {
                throw new AssertionError("an unrelated login was offered the disconnected seat");
            }
        }
        return disconnectedAt;
    }

    private static class TapCheckingReceiver extends HeadlessNetworkGuiGame {
        int checkedTapEvents;

        @Override
        public void handleGameEvents(List<GameEvent> events) {
            var lastTaps = new HashMap<Integer, GameEventCardTapped>();
            for (var event : events) {
                if (event instanceof GameEventCardTapped tap && tap.card() != null) {
                    lastTaps.put(tap.card().getId(), tap);
                }
            }
            for (var tap : lastTaps.values()) {
                if (tap.card().getZone() == ZoneType.Battlefield) {
                    if (tap.card().isTapped() != tap.tapped()) {
                        throw new AssertionError("native tap event disagrees with the Java card view");
                    }
                    checkedTapEvents++;
                }
            }
            super.handleGameEvents(events);
        }
    }

    private static void receiveNativeMatch(int port, boolean remotePriority) throws Exception {
        var login = new LoginEvent("Remote AI", 0, 0, "2.0.16", false);
        long disconnectedAt = disconnectNativeSeat(port, new LoginEvent("Remote\n AI", 0, 0, "2.0.16", false), remotePriority);
        var receiver = new TapCheckingReceiver();
        var tracker = new Tracker();
        NetworkChecksumUtil.setStableChecksum(false);
        int deltas = 0;
        long sequence = -1;
        int selected = -1;
        int spellId = -1;
        Selection selection = Selection.NONE;
        boolean counterOffered = false;
        boolean countered = false;
        boolean onStack = false;
        boolean resolved = false;
        boolean conceded = false;
        try (var socket = new Socket("127.0.0.1", port)) {
            var requests = new ByteArrayOutputStream();
            requests.write(encode(login));
            if (!remotePriority) requests.write(encode(new GuiGameEvent(ProtocolMethod.requestResync)));
            requests.writeTo(socket.getOutputStream());
            while (true) {
                if (!(readEvent(socket, tracker) instanceof GuiGameEvent call)) throw new AssertionError("expected a match GUI message");
                Object[] args = call.getObjects();
                switch (call.getMethod()) {
                    case setGameView -> {
                        if (receiver.getSetGameViewCount() >= 2 || !(args[0] instanceof GameView view))
                            throw new AssertionError("expected the initial and replacement views");
                        long snapshotSequence = (long) args[1];
                        if (snapshotSequence != (receiver.getSetGameViewCount() == 0 ? disconnectedAt : sequence))
                            throw new AssertionError("resync changed the current match sequence");
                        sequence = snapshotSequence;
                        installNativeView(receiver, tracker, view);
                        checkNativeZones(receiver.getGameView(), remotePriority ? 26 : 20);
                    }
                    case openView -> {
                        if (!(args[0] instanceof TrackableCollection<?> players) || players.size() != 1
                                || !(players.get(0) instanceof PlayerView viewer) || viewer.getId() != 1)
                            throw new AssertionError("the wrong player view was opened");
                        receiver.openView(new TrackableCollection<>(List.of(viewer)));
                    }
                    case showPromptMessage -> {
                        if (remotePriority && conceded) continue;
                        var view = receiver.getGameView();
                        if (!remotePriority || !receiver.isOpenViewCalled()
                                || !(args[0] instanceof PlayerView viewer) || viewer.getId() != 1
                                || !viewer.getHasPriority() || view.getPlayers().get(0).getHasPriority())
                            throw new AssertionError("unexpected remote priority prompt");
                        if (view.getPlayerTurn().getId() != viewer.getId()
                                && (view.getPhase() == PhaseType.COMBAT_BEGIN || view.getPhase() == PhaseType.COMBAT_DECLARE_ATTACKERS)) {
                            socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                            continue;
                        }
                        if (view.getPhase() != PhaseType.MAIN1 && view.getPhase() != PhaseType.MAIN2)
                            throw new AssertionError("unexpected phase for the spell fixture");
                        if (view.getPlayerTurn().getId() != viewer.getId()) {
                            var stack = view.getStack();
                            if (args[2] instanceof CardView source) {
                                if (!"Counterspell".equals(source.getName())
                                        || selection.min() != 1 || selection.max() != 1 || selection.targets().size() != 1
                                        || !(selection.targets().get(0) instanceof StackItemView offered)
                                        || stack.size() != 1 || offered.getId() != stack.get(0).getId()
                                        || !"Elite Vanguard".equals(offered.getSourceCard().getName()))
                                    throw new AssertionError("the AI spell was not offered as a legal counterspell target");
                                socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectStackItem, offered), tracker));
                                counterOffered = true;
                            } else if (!counterOffered) {
                                if (stack.isEmpty() && view.getPhase() == PhaseType.MAIN1) {
                                    socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                                    continue;
                                }
                                if (stack.size() != 1 || !"Elite Vanguard".equals(stack.get(0).getSourceCard().getName()))
                                    throw new AssertionError("the AI did not offer priority with its spell pending");
                                var counter = cardIn(viewer, ZoneType.Hand, "Counterspell");
                                socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectCard, counter, null, null), tracker));
                            } else {
                                if (stack.size() == 2) {
                                    if (!"Counterspell".equals(stack.get(0).getSourceCard().getName())
                                            || !stack.get(0).getTargetStackItems().contains(stack.get(1)))
                                        throw new AssertionError("Counterspell did not target the AI's spell on the stack");
                                } else if (stack.isEmpty()) {
                                    cardIn(view.getPlayers().get(0), ZoneType.Graveyard, "Elite Vanguard");
                                    cardIn(viewer, ZoneType.Graveyard, "Counterspell");
                                    countered = true;
                                } else {
                                    throw new AssertionError("the counterspell did not resolve with its target");
                                }
                                socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                            }
                        } else if (selected < 0) {
                            if (!countered || view.getPhase() != PhaseType.MAIN1)
                                throw new AssertionError("the remote turn began before the counterspell resolved");
                            var card = viewer.getCards(ZoneType.Hand).get(0);
                            selected = card.getId();
                            socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectCard, card, null, null), tracker));
                        } else if (args[2] instanceof CardView source) {
                            if (source.getId() != spellId || selection.min() != 1 || selection.max() != 1
                                    || !selection.cards().isEmpty() || selection.targets().size() != 2)
                                throw new AssertionError("the spell did not offer the two legal player targets");
                            var target = receiver.getGameView().getPlayers().get(0);
                            if (selection.targets().stream().noneMatch(candidate -> candidate == target))
                                throw new AssertionError("the offered target did not resolve to the tracked player");
                            socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectPlayer, target, null), tracker));
                        } else if (onStack && !resolved) {
                            if (!selection.equals(Selection.NONE))
                                throw new AssertionError("the target selection was not cleared");
                            socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                        }
                    }
                    case setSelection -> {
                        if (!remotePriority || !(args[0] instanceof Selection next))
                            throw new AssertionError("unexpected target selection");
                        selection = next;
                    }
                    case updateButtons -> {
                        if (!remotePriority) throw new AssertionError("unexpected remote buttons");
                    }
                    case applyDelta -> {
                        if (!receiver.isOpenViewCalled() || !(args[0] instanceof DeltaPacket delta)
                                || delta.getSequenceNumber() != ++sequence)
                            throw new AssertionError("unexpected match packet sequence");
                        receiver.applyDelta(delta);
                        if (!delta.hasChecksum() || delta.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                                receiver.getGameView(), delta.getChecksumProperties(), null))
                            throw new AssertionError("match checksum mismatch at " + sequence);
                        checkNativeZones(receiver.getGameView(), remotePriority ? 26 : 20);
                        deltas++;
                        if (remotePriority && selected >= 0) {
                            var view = receiver.getGameView();
                            var caster = view.getPlayers().get(1);
                            var target = view.getPlayers().get(0);
                            if (spellId < 0) {
                                boolean played = false;
                                for (var card : caster.getCards(ZoneType.Battlefield)) {
                                    if (card.getId() == selected) played = true;
                                }
                                if (!played || view.getPhase() != PhaseType.MAIN1)
                                    throw new AssertionError("the selected land did not enter the battlefield during the prompt");
                                var spell = cardIn(caster, ZoneType.Hand, "Shock");
                                spellId = spell.getId();
                                socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectCard, spell, null, null), tracker));
                            } else if (!onStack) {
                                var stack = view.getStack();
                                if (stack.size() != 1 || stack.get(0).getSourceCard().getId() != spellId
                                        || !stack.get(0).getTargetPlayers().contains(target) || target.getLife() != 20)
                                    throw new AssertionError("the spell did not enter the stack with the selected player");
                                onStack = true;
                            } else if (!resolved) {
                                boolean inGraveyard = false;
                                for (var card : caster.getCards(ZoneType.Graveyard)) {
                                    if (card.getId() == spellId) inGraveyard = true;
                                }
                                if (!inGraveyard || !view.getStack().isEmpty() || target.getLife() != 18)
                                    throw new AssertionError("the spell did not resolve against the selected player");
                                resolved = true;
                                socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                            } else if (!conceded) {
                                if (view.getPhase() != PhaseType.COMBAT_BEGIN) throw new AssertionError("remote priority did not advance");
                                socket.getOutputStream().write(encode(new GuiGameEvent(ProtocolMethod.concede)));
                                conceded = true;
                            }
                        }
                    }
                    case afterGameEnd -> {
                        var view = receiver.getGameView();
                        if (receiver.getSetGameViewCount() != (remotePriority ? 1 : 2) || deltas == 0 || !view.isGameOver() || view.getGameLog() == null
                                || !List.of("Remote AI", "Local AI").contains(view.getWinningPlayerName()))
                            throw new AssertionError("the Java client did not finish the game");
                        if (remotePriority) {
                            if (!conceded || !"Local AI".equals(view.getWinningPlayerName()))
                                throw new AssertionError("remote concession did not end the game");
                            if (receiver.checkedTapEvents == 0)
                                throw new AssertionError("no native tap events were applied to the Java view");
                            System.out.printf("Java verified %d native tap events, countered an AI spell, played a land, resolved a targeted spell, and conceded.%n", receiver.checkedTapEvents);
                        } else {
                            System.out.printf("Java received %d native match deltas through TCP, verified seat recovery and resync, and checked the final game and card zones.%n", deltas);
                        }
                        return;
                    }
                    default -> throw new AssertionError("unexpected match method " + call.getMethod());
                }
            }
        }
    }

    private static CardView cardIn(PlayerView player, ZoneType zone, String name) {
        for (var card : player.getCards(zone)) {
            if (name.equals(card.getName())) return card;
        }
        throw new AssertionError("missing fixture card " + name + " in " + zone);
    }

    private static void installNativeView(HeadlessNetworkGuiGame receiver, Tracker tracker, GameView view) {
        view.setTracker(tracker);
        view.initGameLog();
        if (view.getCombat() != null) view.getCombat().setTracker(tracker);
        for (var player : view.getPlayers()) {
            player.setTracker(tracker);
            // Keep the receiver's tracked players across a replacement view, as GameClientHandler does.
            if (!tracker.hasObj(TrackableTypes.PlayerViewType, player.getId())) {
                tracker.putObj(TrackableTypes.PlayerViewType, player.getId(), player);
            }
            for (var zone : ZoneType.values()) for (var card : player.getCards(zone)) {
                card.setTracker(tracker);
                tracker.putObj(TrackableTypes.CardViewType, card.getId(), card);
            }
        }
        receiver.setGameView(view);
    }

    private static void verifyCardDetails(Path path) throws Exception {
        var receiver = new HeadlessNetworkGuiGame();
        var tracker = new Tracker();
        NetworkChecksumUtil.setStableChecksum(true);
        var channel = reader();
        channel.pipeline().get(CompatibleObjectDecoder.class).setTracker(tracker);
        try (var input = new DataInputStream(Files.newInputStream(path))) {
            for (int step = 0; step < 3; step++) {
                int size = input.readInt();
                if (size < 4 || size > 16 * 1024 * 1024) throw new AssertionError("invalid card detail frame");
                byte[] bytes = input.readNBytes(size);
                if (bytes.length != size) throw new AssertionError("incomplete card detail frame");
                channel.writeInbound(Unpooled.buffer(size + 4).writeInt(size).writeBytes(bytes));
                GuiGameEvent call = channel.readInbound();
                if (step == 0) {
                    if (call.getMethod() != ProtocolMethod.setGameView) throw new AssertionError("missing snapshot");
                    installNativeView(receiver, tracker, (GameView) call.getObjects()[0]);
                } else {
                    if (call.getMethod() != ProtocolMethod.applyDelta) throw new AssertionError("missing delta");
                    var packet = (DeltaPacket) call.getObjects()[0];
                    receiver.applyDelta(packet);
                    if (packet.getSequenceNumber() != step || !packet.hasChecksum()
                            || packet.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                                    receiver.getGameView(), packet.getChecksumProperties(), null)) {
                        throw new AssertionError("card detail checksum mismatch at " + step);
                    }
                }
                var view = receiver.getGameView();
                var player = view.getPlayers().get(0);
                var bears = cardIn(player, ZoneType.Battlefield, "Grizzly Bears");
                ZoneType auraZone = switch (step) {
                    case 0 -> ZoneType.Hand;
                    case 1 -> ZoneType.Battlefield;
                    default -> ZoneType.Graveyard;
                };
                var aura = cardIn(player, auraZone, "Pacifism");
                var text = CardDetailUtil.composeCardText(aura.getCurrentState(), view, true);
                var bearText = CardDetailUtil.composeCardText(bears.getCurrentState(), view, true);
                boolean attached = step == 1;
                if (!text.contains("Enchanted creature can't attack or block.")
                        || text.contains("\n*Attached to " + bears + "*") != attached
                        || bearText.contains("\n=Attached: " + aura + "=") != attached
                        || bearText.contains("Shield counters: 1") != (step > 0)) {
                    throw new AssertionError("unexpected card detail at " + step + ": " + text + " / " + bearText);
                }
                var hand = view.getPlayers().get(1).getCards(ZoneType.Hand);
                if (hand.size() != 1 || !hand.getFirst().getName().isEmpty()
                        || !hand.getFirst().getCurrentState().getOracleText().isEmpty()
                        || !hand.getFirst().getCurrentState().getAbilityText().isEmpty()) {
                    throw new AssertionError("opponent hand leaked card text");
                }
            }
            if (input.read() != -1) throw new AssertionError("extra card detail frames");
        } finally {
            channel.finishAndReleaseAll();
        }
        System.out.println("Java rendered the Rust snapshot and two card detail deltas, preserving attachments, counters and hidden information.");
    }

    private static void playNativeCombat(int port) throws Exception {
        var receiver = new HeadlessNetworkGuiGame();
        var tracker = new Tracker();
        NetworkChecksumUtil.setStableChecksum(false);
        long sequence = 0;
        boolean selectedBlocker = false;
        boolean requestedResync = false;
        boolean confirmedBlock = false;
        boolean sawBlock = false;
        boolean selectedAttacker = false;
        boolean confirmedAttack = false;
        boolean sawAttack = false;
        boolean conceded = false;
        try (var socket = new Socket("127.0.0.1", port)) {
            var out = socket.getOutputStream();
            out.write(encode(new LoginEvent("Remote AI", 0, 0, "2.0.16", false)));
            while (true) {
                if (!(readEvent(socket, tracker) instanceof GuiGameEvent call))
                    throw new AssertionError("expected a combat GUI message");
                var args = call.getObjects();
                switch (call.getMethod()) {
                    case setGameView -> {
                        if (!(args[0] instanceof GameView view) || (long) args[1] != sequence)
                            throw new AssertionError("invalid combat snapshot sequence");
                        installNativeView(receiver, tracker, view);
                        var local = view.getPlayers().get(0);
                        var remote = view.getPlayers().get(1);
                        var bear = cardIn(local, ZoneType.Battlefield, "Grizzly Bears");
                        var courser = cardIn(remote, ZoneType.Battlefield, "Centaur Courser");
                        if (!remote.equals(view.getCombat().getDefender(bear)))
                            throw new AssertionError("snapshot lost the attack's defending player");
                        if (requestedResync && (view.getPhase() != PhaseType.COMBAT_DECLARE_BLOCKERS
                                || !view.getCombat().getPlannedBlockers(bear).contains(courser)
                                || !view.getCombat().getBlockers(bear).isEmpty()))
                            throw new AssertionError("replacement snapshot lost the draft block");
                    }
                    case openView -> {
                        if (!(args[0] instanceof TrackableCollection<?> players) || players.size() != 1
                                || !(players.get(0) instanceof PlayerView viewer) || viewer.getId() != 1)
                            throw new AssertionError("wrong combat seat opened");
                        receiver.openView(new TrackableCollection<>(List.of(viewer)));
                    }
                    case updateButtons -> {
                        if (conceded || !Boolean.TRUE.equals(args[3])) continue;
                        var remote = receiver.getGameView().getPlayers().get(1);
                        var courser = cardIn(remote, ZoneType.Battlefield, "Centaur Courser");
                        if ("Declare blockers".equals(args[1])) {
                            if (!selectedBlocker) {
                                out.write(encode(new GuiGameEvent(ProtocolMethod.selectCard, courser, null, null), tracker));
                                selectedBlocker = true;
                            } else if (receiver.getSetGameViewCount() == 2 && !confirmedBlock) {
                                out.write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                                confirmedBlock = true;
                            }
                        } else if ("Declare attackers".equals(args[1])) {
                            if (!selectedAttacker) {
                                out.write(encode(new GuiGameEvent(ProtocolMethod.selectCard, courser, null, null), tracker));
                                selectedAttacker = true;
                            } else if (!confirmedAttack && receiver.getGameView().getCombat().isAttacking(courser)) {
                                if (courser.isTapped()) throw new AssertionError("draft attack tapped the creature");
                                out.write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                                confirmedAttack = true;
                            }
                        } else {
                            out.write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                        }
                    }
                    case applyDelta -> {
                        if (!(args[0] instanceof DeltaPacket delta) || delta.getSequenceNumber() != ++sequence)
                            throw new AssertionError("unexpected combat delta sequence");
                        receiver.applyDelta(delta);
                        var view = receiver.getGameView();
                        if (!delta.hasChecksum() || delta.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                                view, delta.getChecksumProperties(), null)) {
                            throw new AssertionError("combat delta checksum mismatch");
                        }
                        checkNativeZones(view, 22);
                        var local = view.getPlayers().get(0);
                        var remote = view.getPlayers().get(1);
                        if (selectedBlocker && !sawBlock && view.getPhase() == PhaseType.COMBAT_DECLARE_BLOCKERS) {
                            var bear = cardIn(local, ZoneType.Battlefield, "Grizzly Bears");
                            var courser = cardIn(remote, ZoneType.Battlefield, "Centaur Courser");
                            if (confirmedBlock) {
                                if (!view.getCombat().getBlockers(bear).contains(courser)
                                        || !view.getCombat().getPlannedBlockers(bear).isEmpty())
                                    throw new AssertionError("the block was not committed");
                                sawBlock = true;
                            } else if (!requestedResync && view.getCombat().getPlannedBlockers(bear).contains(courser)) {
                                out.write(encode(new GuiGameEvent(ProtocolMethod.requestResync)));
                                requestedResync = true;
                            }
                        }
                        if (confirmedAttack && !sawAttack && view.getPhase() == PhaseType.COMBAT_DECLARE_ATTACKERS) {
                            var courser = cardIn(remote, ZoneType.Battlefield, "Centaur Courser");
                            if (!courser.isTapped() || !local.equals(view.getCombat().getDefender(courser)))
                                throw new AssertionError("the attack was not committed");
                            sawAttack = true;
                        }
                        if (!conceded && local.getLife() == 17) {
                            if (!sawBlock || !sawAttack || remote.getLife() != 20)
                                throw new AssertionError("combat damaged the wrong player");
                            cardIn(local, ZoneType.Graveyard, "Grizzly Bears");
                            out.write(encode(new GuiGameEvent(ProtocolMethod.concede)));
                            conceded = true;
                        }
                    }
                    case showPromptMessage, setSelection, showCombat -> { }
                    case afterGameEnd -> {
                        if (!conceded || receiver.getSetGameViewCount() != 2 || !receiver.getGameView().isGameOver())
                            throw new AssertionError("combat fixture did not finish");
                        System.out.println("Java declared attackers and blockers, restored planned blocks, and checked combat damage through the native host.");
                        return;
                    }
                    default -> throw new AssertionError("unexpected combat method " + call.getMethod());
                }
            }
        }
    }

    private static void playNativeDamage(int port) throws Exception {
        var receiver = new HeadlessNetworkGuiGame();
        var tracker = new Tracker();
        NetworkChecksumUtil.setStableChecksum(false);
        long sequence = 0;
        int requests = 0;
        int firstAttacker = -1;
        int pendingReply = -1;
        CardView pendingBlocker = null;
        boolean dealtDamage = false;
        try (var socket = new Socket("127.0.0.1", port)) {
            var out = socket.getOutputStream();
            out.write(encode(new LoginEvent("Remote AI", 0, 0, "2.0.16", false)));
            while (true) {
                if (!(readEvent(socket, tracker) instanceof GuiGameEvent call))
                    throw new AssertionError("expected a damage GUI message");
                var args = call.getObjects();
                switch (call.getMethod()) {
                    case setGameView -> {
                        if (!(args[0] instanceof GameView view) || (long) args[1] != sequence)
                            throw new AssertionError("wrong damage snapshot sequence");
                        installNativeView(receiver, tracker, view);
                        if (pendingReply >= 0) {
                            if (view.getPlayers().get(0).getLife() != 20
                                    || view.getCombat().getNumAttackers() != 2 || requests != 2) {
                                throw new AssertionError("damage was dealt before the outstanding assignments finished");
                            }
                            out.write(encode(new ReplyEvent(pendingReply, damageReply(pendingBlocker, 5, 1)), tracker));
                            pendingReply = -1;
                        }
                    }
                    case openView -> {
                        if (!(args[0] instanceof TrackableCollection<?> players) || players.size() != 1
                                || !(players.get(0) instanceof PlayerView viewer) || viewer.getId() != 1)
                            throw new AssertionError("wrong damage seat opened");
                        receiver.openView(new TrackableCollection<>(List.of(viewer)));
                    }
                    case updateButtons -> {
                        if (requests == 0 && Boolean.TRUE.equals(args[3])) {
                            out.write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                        }
                    }
                    case assignCombatDamage -> {
                        requests++;
                        if (!(args[0] instanceof CardView attacker) || !attacker.getCurrentState().hasTrample()
                                || !(args[1] instanceof List<?> blockers) || blockers.size() != 1
                                || !(blockers.get(0) instanceof CardView blocker) || blocker.getLethalDamage() != 4
                                || !Integer.valueOf(6).equals(args[2])
                                || !(args[3] instanceof PlayerView defender) || defender.getId() != 0
                                || !Boolean.TRUE.equals(args[4]) || !Boolean.valueOf(requests < 3).equals(args[5])) {
                            throw new AssertionError("wrong damage prompt contents");
                        }
                        if (requests == 1) {
                            firstAttacker = attacker.getId();
                            out.write(encode(new ReplyEvent(call.getId(), null), tracker));
                        } else if (requests == 2 && attacker.getId() != firstAttacker) {
                            pendingReply = call.getId();
                            pendingBlocker = blocker;
                            out.write(encode(new GuiGameEvent(ProtocolMethod.requestResync)));
                        } else if (requests == 3 && attacker.getId() == firstAttacker) {
                            out.write(encode(new ReplyEvent(call.getId(), damageReply(blocker, 4, 2)), tracker));
                        } else {
                            throw new AssertionError("damage assignments were offered in the wrong order");
                        }
                    }
                    case applyDelta -> {
                        if (!(args[0] instanceof DeltaPacket delta) || delta.getSequenceNumber() != ++sequence)
                            throw new AssertionError("unexpected damage delta sequence");
                        receiver.applyDelta(delta);
                        var view = receiver.getGameView();
                        if (!delta.hasChecksum() || delta.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                                view, delta.getChecksumProperties(), null)) {
                            throw new AssertionError("damage delta checksum mismatch");
                        }
                        checkNativeZones(view, 24);
                        var defender = view.getPlayers().get(0);
                        if (!dealtDamage && defender.getLife() != 20) {
                            if (requests != 3 || defender.getLife() != 17 || defender.getCards(ZoneType.Graveyard).size() != 2)
                                throw new AssertionError("damage did not resolve from the selected assignments");
                            dealtDamage = true;
                            out.write(encode(new GuiGameEvent(ProtocolMethod.concede)));
                        }
                    }
                    case showPromptMessage -> { }
                    case afterGameEnd -> {
                        if (!dealtDamage || receiver.getSetGameViewCount() != 2 || !receiver.getGameView().isGameOver())
                            throw new AssertionError("damage fixture did not finish");
                        System.out.println("Java postponed an assignment, resynchronized, and assigned combat damage through the native host.");
                        return;
                    }
                    default -> throw new AssertionError("unexpected damage method " + call.getMethod());
                }
            }
        }
    }

    private static HashMap<CardView, Integer> damageReply(CardView blocker, int blocked, int trample) {
        var damage = new HashMap<CardView, Integer>();
        damage.put(blocker, blocked);
        damage.put(null, trample);
        return damage;
    }

    private static void playNativeHand(int port) throws Exception {
        var receiver = new HeadlessNetworkGuiGame();
        var tracker = new Tracker();
        NetworkChecksumUtil.setStableChecksum(false);
        long sequence = 0;
        int menus = 0;
        var selectedIds = new int[2];
        try (var socket = new Socket("127.0.0.1", port)) {
            var out = socket.getOutputStream();
            out.write(encode(new LoginEvent("Remote AI", 0, 0, "2.0.16", false)));
            while (true) {
                if (!(readEvent(socket, tracker) instanceof GuiGameEvent call)) {
                    throw new AssertionError("expected a hand action GUI message");
                }
                var args = call.getObjects();
                switch (call.getMethod()) {
                    case setGameView -> {
                        if (!(args[0] instanceof GameView view) || (long) args[1] != sequence)
                            throw new AssertionError("wrong hand action snapshot sequence");
                        installNativeView(receiver, tracker, view);
                        var hand = view.getPlayers().get(1).getCards(ZoneType.Hand);
                        selectedIds[0] = hand.get(0).getId();
                        selectedIds[1] = hand.get(1).getId();
                    }
                    case openView -> {
                        if (!(args[0] instanceof TrackableCollection<?> players) || players.size() != 1
                                || !(players.get(0) instanceof PlayerView viewer) || viewer.getId() != 1)
                            throw new AssertionError("wrong hand action seat opened");
                        receiver.openView(new TrackableCollection<>(List.of(viewer)));
                    }
                    case updateButtons -> {
                        if (!Boolean.TRUE.equals(args[3])) break;
                        if (sequence == 1) {
                            out.write(encode(new GuiGameEvent(ProtocolMethod.selectButtonOk)));
                        } else if (sequence == 0) {
                            var player = receiver.getGameView().getPlayers().get(1);
                            var card = cardIn(player, ZoneType.Hand, "Drifting Meadow");
                            out.write(encode(new GuiGameEvent(ProtocolMethod.selectCard, card, null, null), tracker));
                        }
                    }
                    case getAbilityToPlay -> {
                        menus++;
                        int expected = selectedIds[menus < 3 ? 0 : 1];
                        if (menus > 3 || !(args[0] instanceof CardView card) || card.getId() != expected
                                || !(args[1] instanceof List<?> choices) || choices.size() != 2 || args[2] != null
                                || !(choices.get(0) instanceof SpellAbilityView land)
                                || !(choices.get(1) instanceof SpellAbilityView cycle)
                                || land.getHostCard() != card || cycle.getHostCard() != card
                                || !land.canPlay() || !cycle.canPlay() || land.isSpell() || cycle.isSpell()
                                || !"Play Drifting Meadow".equals(land.getDescription())
                                || !"Cycling {2}".equals(cycle.getDescription())) {
                            throw new AssertionError("wrong hand action choices");
                        }
                        out.write(encode(new ReplyEvent(call.getId(), menus == 1 ? null : menus == 2 ? cycle : land), tracker));
                    }
                    case applyDelta -> {
                        if (!(args[0] instanceof DeltaPacket delta) || delta.getSequenceNumber() != ++sequence)
                            throw new AssertionError("unexpected hand action delta sequence");
                        receiver.applyDelta(delta);
                        var view = receiver.getGameView();
                        if (!delta.hasChecksum() || delta.getChecksum() != NetworkChecksumUtil.computeSampledChecksum(
                                view, delta.getChecksumProperties(), null)) {
                            throw new AssertionError("hand action delta checksum mismatch");
                        }
                        checkNativeZones(view, 26);
                        var player = view.getPlayers().get(1);
                        if (sequence == 1) {
                            var card = cardIn(player, ZoneType.Graveyard, "Drifting Meadow");
                            long tapped = player.getCards(ZoneType.Battlefield).stream().filter(CardView::isTapped).count();
                            if (menus != 2 || card.getId() != selectedIds[0] || view.getStack().size() != 1 || tapped != 2)
                                throw new AssertionError("cycling did not use the requested card and mana");
                        } else if (sequence == 2) {
                            cardIn(player, ZoneType.Hand, "Forest");
                            if (!view.getStack().isEmpty()) throw new AssertionError("cycling did not resolve");
                            var card = cardIn(player, ZoneType.Hand, "Drifting Meadow");
                            out.write(encode(new GuiGameEvent(ProtocolMethod.selectCard, card, null, null), tracker));
                        } else if (sequence == 3) {
                            var land = cardIn(player, ZoneType.Battlefield, "Drifting Meadow");
                            if (menus != 3 || land.getId() != selectedIds[1] || !land.isTapped() || !view.getStack().isEmpty())
                                throw new AssertionError("the requested land did not enter tapped");
                            out.write(encode(new GuiGameEvent(ProtocolMethod.concede)));
                        }
                    }
                    case showPromptMessage -> { }
                    case afterGameEnd -> {
                        if (sequence != 4 || menus != 3 || !receiver.getGameView().isGameOver())
                            throw new AssertionError("hand action fixture did not finish");
                        System.out.println("Java cancelled, cycled, and played a land through the native host.");
                        return;
                    }
                    default -> throw new AssertionError("unexpected hand action method " + call.getMethod());
                }
            }
        }
    }

    private static void checkNativeZones(GameView view, int expectedCards) {
        var players = view.getPlayers();
        if (players.size() != 2) throw new AssertionError("expected two players");
        var ids = new HashSet<Integer>();
        for (var player : players) {
            for (var zone : List.of(ZoneType.Hand, ZoneType.Library, ZoneType.Battlefield, ZoneType.Graveyard, ZoneType.Exile)) {
                for (var card : player.getCards(zone)) {
                    if (!ids.add(card.getId()) || card.getOwner() == null
                            || card.getOwner().getId() != player.getId() || card.getZone() != zone)
                        throw new AssertionError("inconsistent card in " + zone + ": " + card.getId());
                    boolean publicZone = zone == ZoneType.Battlefield || zone == ZoneType.Graveyard || zone == ZoneType.Exile;
                    boolean identityVisible = publicZone || (zone == ZoneType.Hand && player.getId() == 1);
                    if ((publicZone && !card.canBeShownToAny(players)) || identityVisible == card.getName().isEmpty())
                        throw new AssertionError("incorrect card visibility in " + zone);
                }
            }
        }
        for (var item : view.getStack()) {
            var card = item.getSourceCard();
            if (card != null && (!ids.add(card.getId()) || card.getZone() != ZoneType.Stack))
                throw new AssertionError("inconsistent card on the stack: " + card.getId());
        }
        if (ids.size() != expectedCards) throw new AssertionError("the match lost cards from the client view");
    }

    private static void expectResync(Socket peer, int id) throws Exception {
        if (!(readEvent(peer) instanceof GuiGameEvent event) || event.getId() != id
                || event.getMethod() != ProtocolMethod.requestResync || event.getObjects().length != 0
                || event.getEncodedObjects() != null) {
            throw new AssertionError("incorrect resync request for sequence " + id);
        }
    }

    private static CardView battlefieldCard(GameView view, int id) {
        for (var player : view.getPlayers()) {
            for (var card : player.getCards(ZoneType.Battlefield)) {
                if (card.getId() == id) return card;
            }
        }
        throw new AssertionError("missing battlefield card " + id);
    }

    private static void expectCombatSnapshot(Socket peer) throws Exception {
        if (!(readEvent(peer) instanceof GuiGameEvent event) || event.getMethod() != ProtocolMethod.setGameView
                || event.getObjects().length != 2 || !(event.getObjects()[0] instanceof GameView view)
                || !Long.valueOf(27).equals(event.getObjects()[1])) {
            throw new AssertionError("incorrect rebuilt combat snapshot");
        }
        var opponent = view.getPlayers().get(0);
        var combat = view.getCombat();
        var firstAttacker = battlefieldCard(view, 7);
        var secondAttacker = battlefieldCard(view, 8);
        var band = combat.getAttackingBandsOf(opponent).iterator().next();
        if (combat.getNumAttackers() != 4 || band.size() != 2
                || band.get(0) != firstAttacker || band.get(1) != secondAttacker
                || combat.getDefender(firstAttacker) != opponent
                || combat.getDefender(secondAttacker) != opponent
                || combat.getBlockers(band).get(0) != battlefieldCard(view, 10)
                || combat.getPlannedBlockers(band).get(0) != battlefieldCard(view, 11)
                || combat.getDefender(battlefieldCard(view, 9)) != battlefieldCard(view, 12)
                || combat.getDefender(battlefieldCard(view, 13)).getId() != -1) {
            throw new AssertionError("rebuilt snapshot changed combat assignments or shared card identity");
        }
        var stack = view.getStack();
        var spell = stack.get(1);
        var top = stack.get(0);
        if (stack.size() != 2 || spell.getId() != 41 || top.getId() != 42
                || top.getActivatingPlayer() != opponent || top.getTargetStackItems().get(0) != spell
                || top.getTargetCards().get(0) != firstAttacker || spell.getSourceCard().getId() != 14
                || spell.getSourceCard().getZone() != ZoneType.Stack
                || spell.getSubInstance().getId() != 43
                || spell.getSubInstance().getSourceCard() != spell.getSourceCard()) {
            throw new AssertionError("rebuilt snapshot changed stack order or shared target identity");
        }
        var keywords = firstAttacker.getCurrentState().getKeywords();
        var expected = fixtureKeywords();
        if (!expected.equals(keywords)
                || !List.copyOf(expected.getValues(Keyword.FLYING))
                        .equals(List.copyOf(keywords.getValues(Keyword.FLYING)))) {
            throw new AssertionError("rebuilt snapshot changed keyword groups");
        }
    }

    private static void installCombat(GameView view, PlayerView player, PlayerView opponent, CardView card) {
        var second = new CardView(8, view.getTracker());
        var third = new CardView(9, view.getTracker());
        var fourth = new CardView(13, view.getTracker());
        var blocker = new CardView(10, view.getTracker());
        var planned = new CardView(11, view.getTracker());
        var defendedCard = new CardView(12, view.getTracker());
        var missingDefender = new CardView(-1, view.getTracker());
        player.set(TrackableProperty.Battlefield, new TrackableCollection<>(List.of(card, second, third, fourth)));
        opponent.set(TrackableProperty.Battlefield, new TrackableCollection<>(List.of(blocker, planned, defendedCard)));
        var combat = new CombatView(view.getTracker());
        combat.addAttackingBand(List.of(card, second), opponent, List.of(blocker), List.of(planned));
        combat.addAttackingBand(List.of(third), defendedCard, null, null);
        combat.addAttackingBand(List.of(fourth), missingDefender, null, null);
        view.set(TrackableProperty.Turn, 4);
        view.set(TrackableProperty.Phase, PhaseType.COMBAT_DECLARE_BLOCKERS);
        view.set(TrackableProperty.CombatView, combat);
    }

    private static StackItemView installStack(GameView view, PlayerView opponent, CardView card) {
        var spell = new StackItemView(41, view.getTracker());
        var reply = new StackItemView(42, view.getTracker());
        var sub = new StackItemView(43, view.getTracker());
        var source = new CardView(14, view.getTracker());
        source.set(TrackableProperty.Zone, ZoneType.Stack);
        source.set(TrackableProperty.Name, "Source on the stack");
        spell.set(TrackableProperty.Description, "First stack item");
        spell.set(TrackableProperty.SourceCard, source);
        spell.set(TrackableProperty.SubInstance, sub);
        sub.set(TrackableProperty.SourceCard, source);
        reply.set(TrackableProperty.Description, "Top stack item");
        reply.set(TrackableProperty.ActivatingPlayer, opponent);
        reply.set(TrackableProperty.TargetStackItems, new TrackableCollection<>(spell));
        reply.set(TrackableProperty.TargetCards, new TrackableCollection<>(card));
        view.set(TrackableProperty.Stack, new TrackableCollection<>(List.of(reply, spell)));
        return reply;
    }

    private static KeywordCollectionView fixtureKeywords() {
        return new KeywordCollectionView(List.of(
                new DefaultKeywordView("first", Keyword.FLYING, "First 🦀", "reminder A"),
                new DefaultKeywordView("other", Keyword.VIGILANCE, "Other", "reminder B"),
                new DefaultKeywordView("second", Keyword.FLYING, "Second", "reminder C")));
    }

    private static byte[] stackDelta(GameView view, StackItemView item, CardView card,
            int sequence) throws Exception {
        var properties = new EnumMap<TrackableProperty, Object>(TrackableProperty.class);
        properties.put(TrackableProperty.Description, "Updated stack item");
        item.set(TrackableProperty.Description, "Updated stack item");
        var changes = new HashMap<Integer, Map<TrackableProperty, Object>>();
        changes.put(DeltaPacket.makeDeltaKey(item), properties);
        var cardState = card.getCurrentState();
        cardState.set(TrackableProperty.Keywords, KeywordCollectionView.EMPTY);
        var cardProperties = new EnumMap<TrackableProperty, Object>(TrackableProperty.class);
        cardProperties.put(TrackableProperty.Keywords, KeywordCollectionView.EMPTY);
        changes.put(DeltaPacket.makeDeltaKey(cardState), cardProperties);
        int[] sample = {TrackableProperty.Description.ordinal(), TrackableProperty.SubInstance.ordinal(),
                TrackableProperty.SourceCard.ordinal(), TrackableProperty.ActivatingPlayer.ordinal(),
                TrackableProperty.TargetCards.ordinal(), TrackableProperty.TargetStackItems.ordinal(),
                TrackableProperty.Keywords.ordinal()};
        int checksum = NetworkChecksumUtil.computeSampledChecksum(view, sample, null);
        var packet = new DeltaPacket(sequence, changes, null, checksum, sample);
        return encode(new GuiGameEvent(ProtocolMethod.applyDelta, packet));
    }

    private static byte[] lifeDelta(GameView view, PlayerView player, int sequence,
            int life, boolean corrupt) throws Exception {
        player.set(TrackableProperty.Life, life);
        var properties = new EnumMap<TrackableProperty, Object>(TrackableProperty.class);
        properties.put(TrackableProperty.Life, life);
        var changes = new HashMap<Integer, Map<TrackableProperty, Object>>();
        changes.put(DeltaPacket.makeDeltaKey(player), properties);
        int[] sample = {TrackableProperty.Name.ordinal(), TrackableProperty.Battlefield.ordinal(),
                TrackableProperty.Life.ordinal(), TrackableProperty.Owner.ordinal(),
                TrackableProperty.Mana.ordinal(), TrackableProperty.ChosenColors.ordinal(),
                TrackableProperty.Counters.ordinal(), TrackableProperty.Keywords.ordinal()};
        int checksum = NetworkChecksumUtil.computeSampledChecksum(view, sample, null);
        var packet = new DeltaPacket(sequence, changes, null, corrupt ? checksum ^ 1 : checksum, sample);
        return encode(new GuiGameEvent(ProtocolMethod.applyDelta, packet));
    }

    private static byte[] stableCombatDelta(GameView view, CardView card,
            PlayerView defender, int sequence, boolean clear) throws Exception {
        var properties = new EnumMap<TrackableProperty, Object>(TrackableProperty.class);
        if (clear) {
            view.set(TrackableProperty.CombatView, null);
            properties.put(TrackableProperty.CombatView, null);
        } else {
            var combat = new CombatView(view.getTracker());
            combat.addAttackingBand(List.of(card), defender, null, null);
            view.set(TrackableProperty.CombatView, combat);
            var blockers = new ArrayList<List<Integer>>();
            blockers.add(null);
            blockers.add(List.of());
            properties.put(TrackableProperty.CombatView, new DeltaPacket.CombatData(
                    List.of(List.of(card.getId(), 999), List.of(card.getId())),
                    List.of(new int[] {1, defender.getId()}, new int[] {1, 999}),
                    blockers, blockers));
        }
        var changes = new HashMap<Integer, Map<TrackableProperty, Object>>();
        changes.put(DeltaPacket.makeDeltaKey(view), properties);
        return stableDelta(view, sequence, changes);
    }

    private static byte[] stableDelta(GameView view, int sequence,
            Map<Integer, Map<TrackableProperty, Object>> changes) throws Exception {
        NetworkChecksumUtil.setStableChecksum(true);
        int[] sample = {};
        int checksum = NetworkChecksumUtil.computeSampledChecksum(view, sample, null);
        NetworkChecksumUtil.setStableChecksum(false);
        var packet = new DeltaPacket(sequence, changes, null, checksum, sample);
        return encode(new GuiGameEvent(ProtocolMethod.applyDelta, packet));
    }

    private static LobbyUpdateEvent seating() {
        var lobby = new ServerGameLobby();
        int slot = lobby.connectPlayer("Fixture player", 1, 0);
        var channel = new EmbeddedChannel();
        try {
            var client = new RemoteClient(channel);
            client.setIndex(slot);
            var update = new LobbyUpdateEvent(lobby.getData());
            update.updateForClient(client);
            if (update.getSlot() != 1) throw new AssertionError("incorrect seat");
            return update;
        } finally {
            channel.finishAndReleaseAll();
        }
    }

    private static GuiGameEvent resume() {
        var rules = new GameRules(GameType.Constructed);
        var game = new Match(rules, List.of(), "Reconnect fixture").createGame();
        return new GuiGameEvent(ProtocolMethod.setGameView, game.getView(), -1L);
    }

    private static void serve(Path portFile) throws Exception {
        NetworkChecksumUtil.setStableChecksum(false);
        byte[] seating = encode(seating());
        var view = (GameView) resume().getObjects()[0];
        var player = new PlayerView(1, view.getTracker());
        player.set(TrackableProperty.Name, "Fixture player");
        var opponent = new PlayerView(2, view.getTracker());
        opponent.set(TrackableProperty.Name, "Fixture opponent 🦀" + (char) 0xd800);
        var card = new CardView(7, view.getTracker());
        card.set(TrackableProperty.Name, "Fixture card");
        card.set(TrackableProperty.Owner, player);
        card.set(TrackableProperty.ChosenColors, new ArrayList<>(List.of("blue", "white")));
        var counters = HashMultiset.<CounterType>create();
        counters.add(CounterEnumType.P1P1, 2);
        counters.add(CounterType.getType("checksum counter"));
        counters.add(CounterType.getType("Flying"), 3);
        card.set(TrackableProperty.Counters, counters);
        card.getCurrentState().set(TrackableProperty.Name, "Fixture card");
        card.getCurrentState().set(TrackableProperty.Keywords, fixtureKeywords());
        player.set(TrackableProperty.Battlefield, new TrackableCollection<>(card));
        player.set(TrackableProperty.Mana, new HashMap<>(Map.of((byte) 2, 1, (byte) 16, 3)));
        view.set(TrackableProperty.Players, new TrackableCollection<>(List.of(opponent, player)));
        byte[] resume = encode(new GuiGameEvent(ProtocolMethod.setGameView, view, 23L));
        byte[] open = encode(new GuiGameEvent(ProtocolMethod.openView, new TrackableCollection<>(player)));
        byte[] correct = lifeDelta(view, player, 24, 17, false);
        byte[] incorrect = lifeDelta(view, player, 25, 15, true);
        byte[] stillIncorrect = lifeDelta(view, player, 26, 10, true);
        player.set(TrackableProperty.Life, 31);
        installCombat(view, player, opponent, card);
        var stackItem = installStack(view, opponent, card);
        byte[] replacement = encode(new GuiGameEvent(ProtocolMethod.setGameView, view, 27L));
        byte[] verifySnapshot = stableDelta(view, 28, null);
        byte[] updateStackItem = stackDelta(view, stackItem, card, 29);
        byte[] combat = stableCombatDelta(view, card, opponent, 30, false);
        byte[] clearedCombat = stableCombatDelta(view, card, opponent, 31, true);
        byte[] incorrectAfterReplacement = lifeDelta(view, player, 32, 29, true);
        try (var listener = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
            listener.setSoTimeout(20_000);
            Files.writeString(portFile, listener.getLocalPort() + "\n");
            try (var peer = listener.accept()) {
                readLogin(peer);
                OutputStream out = peer.getOutputStream();
                out.write(seating, 0, 2);
                out.flush();
                out.write(seating, 2, seating.length - 2);
            }
            try (var peer = listener.accept()) {
                readLogin(peer);
                peer.getOutputStream().write(seating);
                peer.getOutputStream().write(resume);
                peer.getOutputStream().write(open);
                peer.getOutputStream().write(correct);
                peer.getOutputStream().write(incorrect);
                peer.getOutputStream().write(stillIncorrect);
                expectResync(peer, 25);
                peer.getOutputStream().write(replacement);
                expectCombatSnapshot(peer);
                peer.getOutputStream().write(verifySnapshot);
                peer.getOutputStream().write(updateStackItem);
                peer.getOutputStream().write(combat);
                peer.getOutputStream().write(clearedCombat);
                peer.getOutputStream().write(incorrectAfterReplacement);
                expectResync(peer, 32);
                if (peer.getInputStream().read() != -1) {
                    throw new AssertionError("unexpected duplicate resync request");
                }
            }
        }
        System.out.println("Java received both login frames and sent the seat, resume state, and open view.");
        System.out.println("Java received one resync request per snapshot after sending incorrect checksums.");
        System.out.println("Java decoded the Rust-rebuilt in-combat snapshot with combat assignments and stack links.");
    }

    public static void main(String[] args) throws Exception {
        TestUtils.ensureFModelInitialized();
        switch (args[0]) {
            case "capture" -> Files.write(Path.of(args[1]), encode(seating()));
            case "capture-resume" -> Files.write(Path.of(args[1]), encode(resume()));
            case "verify" -> {
                LobbyUpdateEvent update = decode(Files.readAllBytes(Path.of(args[1])));
                if (update == null || update.getSlot() != 1 || update.getState() == null) {
                    throw new AssertionError("invalid seating fixture");
                }
            }
            case "verify-resume" -> {
                GuiGameEvent event = decode(Files.readAllBytes(Path.of(args[1])));
                if (event == null || event.getMethod() != ProtocolMethod.setGameView
                        || event.getObjects().length != 2 || !(event.getObjects()[0] instanceof GameView)
                        || !Long.valueOf(-1).equals(event.getObjects()[1])) {
                    throw new AssertionError("invalid resume fixture");
                }
            }
            case "serve" -> serve(Path.of(args[1]));
            case "receive-native-match" -> receiveNativeMatch(Integer.parseInt(args[1]), false);
            case "play-native-match" -> receiveNativeMatch(Integer.parseInt(args[1]), true);
            case "play-native-combat" -> playNativeCombat(Integer.parseInt(args[1]));
            case "play-native-damage" -> playNativeDamage(Integer.parseInt(args[1]));
            case "play-native-hand" -> playNativeHand(Integer.parseInt(args[1]));
            case "verify-card-details" -> verifyCardDetails(Path.of(args[1]));
            default -> throw new IllegalArgumentException(args[0]);
        }
    }
}
