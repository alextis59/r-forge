package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.replacement.ReplacementType;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class SingleDrawTrace extends SimulationTest {
    private static final String ARCHIVE = "Alhammarret's Archive";
    private static final String PHIAL = "Phial of Galadriel";
    private static final String THOUGHT = "Thought Reflection";
    private static final String CHAINS = "Chains of Mephistopheles";
    private static final String REED = "Reed Richards, Smartest Man";
    private static final String CONUNDRUM = "Living Conundrum";
    private static final String JACE = "Jace, Wielder of Mysteries";
    private static final String ORMOS = "Ormos, Archive Keeper";

    private record Board(Game game, Player actor, Player other) {}

    private Board fixture(List<String> own, List<String> opposite, int library) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(0);
        Player other = game.getPlayers().get(1);
        actor.setTeam(0);
        other.setTeam(1);
        for (Player player : List.of(actor, other)) {
            player.setLife(20, null);
            for (int i = 0; i < library; i++) {
                addCardToZone("Island", player, ZoneType.Library);
            }
        }
        for (String card : own) addCard(card, actor);
        for (String card : opposite) addCard(card, other);
        for (Card card : game.getCardsIn(ZoneType.Battlefield)) {
            if (card.isPlaneswalker()) {
                card.setCounters(CounterEnumType.LOYALTY, Integer.parseInt(card.getBaseLoyalty()));
            }
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return new Board(game, actor, other);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void draw(Board board, int count) {
        board.actor().drawCards(count);
        finish(board.game());
    }

    private static void chooseFirst(Board board, String source) {
        Player actor = board.actor();
        actor.dangerouslySetController(new PlayerControllerAi(board.game(), actor, actor.getLobbyPlayer()) {
            @Override
            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> choices) {
                for (ReplacementEffect choice : choices) {
                    if (choice.getMode() == ReplacementType.Draw && choice.getHostCard().getName().equals(source)) {
                        return choice;
                    }
                }
                return super.chooseSingleReplacementEffect(choices);
            }
        });
    }

    private static String state(Player player) {
        long treasure = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isToken() && card.getType().hasSubtype("Treasure")).count();
        return player.getLife() + "/" + player.getCardsIn(ZoneType.Hand).size()
                + "/" + player.getCardsIn(ZoneType.Library).size()
                + "/" + player.getCardsIn(ZoneType.Graveyard).size() + "/" + treasure;
    }

    private static void checkpoint(Board board, String label, String stage) {
        String result = board.actor().hasWon() ? "one" : board.other().hasWon() ? "two" : "playing";
        System.out.printf("TRACE single-draw|%s|%s|%s|%s|%s%n",
                label, stage, state(board.actor()), state(board.other()), result);
    }

    private static void conundrumCheckpoint(Board board, Player player, String stage) {
        Card host = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(CONUNDRUM)).findFirst().orElseThrow();
        String result = board.actor().hasWon() ? "one" : board.other().hasWon() ? "two" : "playing";
        System.out.printf("TRACE single-draw|conundrum|%s|%d|%d/%d|%b/%b/%b|%d|%d/%d|%d|%s%n",
                stage, player == board.actor() ? 0 : 1, host.getNetPower(), host.getNetToughness(),
                host.hasKeyword("Flying"), host.hasKeyword("Vigilance"), host.hasKeyword("Hexproof"),
                host.getCounters(CounterEnumType.P1P1), player.getCardsIn(ZoneType.Hand).size(),
                player.getCardsIn(ZoneType.Library).size(), board.game().getStack().size(), result);
    }

    private static void announce(Player player, SpellAbility ability, GameEntity target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, action -> {
            if (target != null) action.getTargets().add(target);
        })) {
            throw new AssertionError("could not play " + ability);
        }
        finish(player.getGame());
    }

    private void cast(Player player, String name, Card target) {
        var ability = addCardToZone(name, player, ZoneType.Hand).getSpellAbilities().get(0);
        announce(player, ability, target);
        player.getGame().getStack().resolveStack();
        finish(player.getGame());
    }

    private static void activateJace(Board board, ApiType api, Player target) {
        Card host = board.actor().getCardsIn(ZoneType.Battlefield).get(0);
        var action = host.getSpellAbilities().stream().filter(ability -> ability.getApi() == api)
                .findFirst().orElseThrow();
        announce(board.actor(), action, target);
    }

    private static void resolve(Board board) {
        board.game().getStack().resolveStack();
        finish(board.game());
    }

    private static void jaceCheckpoint(Board board, String stage) {
        int loyalty = board.actor().getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(JACE))
                .mapToInt(card -> card.getCounters(CounterEnumType.LOYALTY)).findFirst().orElse(0);
        checkpoint(board, "jace", stage + "/" + loyalty + "/" + board.game().getStack().size());
    }

    private Board jaceUltimate(int size, int loyalty, List<String> others) {
        Board board = fixture(List.of(JACE), others, size);
        board.actor().getCardsIn(ZoneType.Battlefield).get(0).setCounters(CounterEnumType.LOYALTY, loyalty);
        return board;
    }

    private static void ormosCheckpoint(Board board, String stage) {
        checkpoint(board, "ormos", stage + "/" + ormosCounters(board) + "/" + board.game().getStack().size());
    }

    private static int ormosCounters(Board board) {
        return board.actor().getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(ORMOS))
                .mapToInt(card -> card.getCounters(CounterEnumType.P1P1)).findFirst().orElse(0);
    }

    private void activateOrmos(Board board) {
        for (String name : List.of("Island", "Forest", "Shock")) addCardToZone(name, board.actor(), ZoneType.Hand);
        Card host = board.actor().getCardsIn(ZoneType.Battlefield).get(0);
        announce(board.actor(), host.getSpellAbilities().stream().filter(ability -> ability.getApi() == ApiType.Draw)
                .findFirst().orElseThrow(), null);
    }

    private void runOrmos() {
        Board paid = fixture(List.of(ORMOS, "Island", "Island", "Island"), List.of(), 2);
        var host = paid.actor().getCardsIn(ZoneType.Battlefield).get(0);
        var activation = host.getSpellAbilities().stream().filter(ability -> ability.getApi() == ApiType.Draw)
                .findFirst().orElseThrow();
        activation.setActivatingPlayer(paid.actor());
        for (String name : List.of("Island", "Island", "Forest")) addCardToZone(name, paid.actor(), ZoneType.Hand);
        if (activation.getPayCosts().canPay(activation, paid.actor(), false)) {
            throw new AssertionError("only two names are available for the discard");
        }
        ormosCheckpoint(paid, "too-few-names");
        addCardToZone("Shock", paid.actor(), ZoneType.Hand);
        announce(paid.actor(), activation, null);
        ormosCheckpoint(paid, "paid");
        resolve(paid);
        ormosCheckpoint(paid, "resolved");

        Board empty = fixture(List.of(ORMOS), List.of(), 0);
        draw(empty, 2);
        ormosCheckpoint(empty, "empty");
        empty.other().drawCards(1);
        finish(empty.game());
        ormosCheckpoint(empty, "other-loses");
        Board prevented = fixture(List.of(ORMOS), List.of("Solemnity"), 0);
        draw(prevented, 2);
        ormosCheckpoint(prevented, "prevented");
        Board doubled = fixture(List.of(ORMOS, "Doubling Season"), List.of(), 0);
        draw(doubled, 2);
        System.out.println("DIVERGENCE single-draw|ormos-doubling|" + ormosCounters(doubled));

        Board activated = fixture(List.of(ORMOS, "Doubling Season", "Island", "Island", "Island"), List.of(), 2);
        activateOrmos(activated);
        resolve(activated);
        ormosCheckpoint(activated, "doubled-activation");

        Board removed = fixture(List.of(ORMOS, "Island", "Island", "Island"), List.of(), 2);
        activateOrmos(removed);
        var source = removed.actor().getCardsIn(ZoneType.Battlefield).get(0);
        removed.game().getAction().moveToGraveyard(source, null);
        resolve(removed);
        ormosCheckpoint(removed, "source-gone");
    }

    private void runJace() {
        Board opponent = fixture(List.of(JACE), List.of(), 3);
        activateJace(opponent, ApiType.Mill, opponent.other());
        jaceCheckpoint(opponent, "opponent-paid");
        resolve(opponent);
        jaceCheckpoint(opponent, "opponent-resolved");

        Board exactly = fixture(List.of(JACE), List.of(), 3);
        activateJace(exactly, ApiType.Mill, exactly.actor());
        resolve(exactly);
        jaceCheckpoint(exactly, "self-drew-last");
        draw(exactly, 1);
        jaceCheckpoint(exactly, "next-draw-wins");

        Board shortLibrary = fixture(List.of(JACE), List.of(), 2);
        activateJace(shortLibrary, ApiType.Mill, shortLibrary.actor());
        resolve(shortLibrary);
        jaceCheckpoint(shortLibrary, "self-milled-out");

        Board invalid = fixture(List.of(JACE), List.of("Plains", "Plains", "Plains"), 3);
        activateJace(invalid, ApiType.Mill, invalid.other());
        cast(invalid.other(), "Teferi's Protection", null);
        resolve(invalid);
        jaceCheckpoint(invalid, "protected-target");

        int[] counts = {0, 6, 7, 8};
        String[] stages = {"zero", "six", "seven", "eight"};
        for (int i = 0; i < counts.length; i++) {
            Board ultimate = jaceUltimate(counts[i], 8, List.of());
            activateJace(ultimate, ApiType.Draw, null);
            if (counts[i] == 6) jaceCheckpoint(ultimate, "ultimate-paid");
            resolve(ultimate);
            jaceCheckpoint(ultimate, stages[i]);
        }

        for (int loyalty : List.of(8, 9)) {
            Board blocked = jaceUltimate(1, loyalty, List.of("Platinum Angel"));
            activateJace(blocked, ApiType.Draw, null);
            resolve(blocked);
            jaceCheckpoint(blocked, loyalty == 8 ? "win-blocked-source-gone" : "win-blocked-source-remains");
        }

        Board limited = jaceUltimate(2, 8, List.of("Narset, Parter of Veils"));
        activateJace(limited, ApiType.Draw, null);
        resolve(limited);
        jaceCheckpoint(limited, "draw-limited");

        for (boolean actorFirst : List.of(true, false)) {
            Board shared = fixture(List.of(JACE, "Island", "Island"), List.of(JACE), 0);
            Player active = actorFirst ? shared.actor() : shared.other();
            shared.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, active);
            cast(shared.actor(), "Vision Skeins", null);
            jaceCheckpoint(shared, actorFirst ? "one-draws-first" : "two-draws-first");
        }
    }

    private void runJaceAtTable() {
        Game game = initAndCreateThreePlayerGame();
        game.EXPERIMENTAL_RESTORE_SNAPSHOT = false;
        for (int i = 0; i < 3; i++) {
            Player player = game.getPlayers().get(i);
            player.setTeam(i);
            player.setLife(20, null);
            if (i < 2) {
                for (int j = 0; j < 3; j++) addCardToZone("Island", player, ZoneType.Library);
            }
        }
        Player one = game.getPlayers().get(0);
        Player two = game.getPlayers().get(1);
        Player three = game.getPlayers().get(2);
        addCard("Island", one);
        addCard("Island", one);
        addCard(JACE, three).setCounters(CounterEnumType.LOYALTY, 4);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, two);
        finish(game);
        cast(one, "Vision Skeins", null);
        List<Player> players = List.of(one, two, three);
        Player winner = players.stream().filter(Player::hasWon).findFirst().orElseThrow();
        System.out.printf("TRACE single-draw|jace-table|%d,%d,%d|%d%n",
                one.getCardsIn(ZoneType.Hand).size(), two.getCardsIn(ZoneType.Hand).size(),
                three.getCardsIn(ZoneType.Hand).size(), players.indexOf(winner));
    }

    private void runConundrum() {
        Board entry = fixture(List.of("Elemental Bond", "Island", "Island", "Island", "Island", "Island"), List.of(), 0);
        cast(entry.actor(), CONUNDRUM, null);
        conundrumCheckpoint(entry, entry.actor(), "entered-empty");
        entry.game().getStack().resolveStack();
        finish(entry.game());
        conundrumCheckpoint(entry, entry.actor(), "entry-trigger-resolved");

        Board form = fixture(List.of(CONUNDRUM, "Forest"), List.of("Underworld Dreams"), 1);
        Card host = form.actor().getCardsIn(ZoneType.Battlefield).get(0);
        conundrumCheckpoint(form, form.actor(), "printed");
        cast(form.actor(), "Battlegrowth", host);
        draw(form, 2);
        conundrumCheckpoint(form, form.actor(), "last-card");
        addCardToZone("Island", form.actor(), ZoneType.Library);
        finish(form.game());
        conundrumCheckpoint(form, form.actor(), "refilled");
        form.actor().mill(1, ZoneType.Graveyard,
                new SpellAbility.EmptySa(ApiType.Mill, host, form.actor()), AbilityKey.newMap());
        finish(form.game());
        conundrumCheckpoint(form, form.actor(), "milled");

        Board removed = fixture(List.of(CONUNDRUM), List.of(), 0);
        Card dressDown = addCard("Dress Down", removed.other());
        finish(removed.game());
        conundrumCheckpoint(removed, removed.actor(), "dress-down");
        removed.game().getAction().moveToGraveyard(dressDown, null);
        finish(removed.game());
        conundrumCheckpoint(removed, removed.actor(), "restored");
        addCard("Humility", removed.other());
        finish(removed.game());
        draw(removed, 1);
        conundrumCheckpoint(removed, removed.actor(), "unprotected-draw");

        Board stolen = fixture(List.of(CONUNDRUM, "Humility"), List.of("Island", "Island", "Island", "Island"), 1);
        Card captured = stolen.actor().getCardsIn(ZoneType.Battlefield).get(0);
        Card humility = stolen.actor().getCardsIn(ZoneType.Battlefield).get(1);
        stolen.actor().mill(1, ZoneType.Graveyard,
                new SpellAbility.EmptySa(ApiType.Mill, captured, stolen.actor()), AbilityKey.newMap());
        stolen.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, stolen.other());
        finish(stolen.game());
        cast(stolen.other(), "Control Magic", captured);
        conundrumCheckpoint(stolen, stolen.other(), "new-controller");
        stolen.game().getAction().moveToGraveyard(humility, null);
        finish(stolen.game());
        conundrumCheckpoint(stolen, stolen.other(), "new-library");
        stolen.other().drawCards(2);
        finish(stolen.game());
        conundrumCheckpoint(stolen, stolen.other(), "new-library-empty");
    }

    private void run() {
        Board archive = fixture(List.of(ARCHIVE), List.of(), 20);
        archive.game().getPhaseHandler().devModeSet(PhaseType.DRAW, archive.actor());
        draw(archive, 1);
        checkpoint(archive, "archive", "first");
        draw(archive, 1);
        checkpoint(archive, "archive", "extra");
        archive.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, archive.actor());
        draw(archive, 1);
        checkpoint(archive, "archive", "main");
        archive.actor().gainLife(2, null, null);
        checkpoint(archive, "archive", "life");

        Board phial = fixture(List.of(PHIAL, ARCHIVE), List.of(), 20);
        phial.game().getPhaseHandler().devModeSet(PhaseType.DRAW, phial.actor());
        draw(phial, 1);
        checkpoint(phial, "phial", "empty");
        draw(phial, 1);
        checkpoint(phial, "phial", "nonempty");
        Board plain = fixture(List.of(PHIAL), List.of(), 20);
        for (int life : List.of(5, 6)) {
            plain.actor().setLife(life, null);
            plain.actor().gainLife(2, null, null);
            checkpoint(plain, "phial", life == 5 ? "low-life" : "above-threshold");
        }

        Board reed = fixture(List.of(REED), List.of(), 20);
        draw(reed, 1);
        checkpoint(reed, "reed", "main");
        draw(reed, 1);
        for (Player player : reed.game().getPlayers()) player.onCleanupPhase();
        reed.game().getPhaseHandler().devModeSet(PhaseType.UPKEEP, reed.other());
        draw(reed, 1);
        checkpoint(reed, "reed", "next-turn");
        Board drawStep = fixture(List.of(REED), List.of(), 20);
        drawStep.game().getPhaseHandler().devModeSet(PhaseType.DRAW, drawStep.actor());
        for (String stage : List.of("first", "second", "third")) {
            draw(drawStep, 1);
            checkpoint(drawStep, "reed", stage);
        }

        Board doubles = fixture(List.of(THOUGHT, THOUGHT), List.of(), 20);
        draw(doubles, 2);
        checkpoint(doubles, "thought", "two-copies");
        Board group = fixture(List.of(THOUGHT), List.of("Alms Collector"), 20);
        draw(group, 1);
        checkpoint(group, "thought", "collector");
        Board limit = fixture(List.of(THOUGHT), List.of("Spirit of the Labyrinth"), 20);
        draw(limit, 1);
        draw(limit, 1);
        checkpoint(limit, "thought", "limit");

        Board scrivener = fixture(List.of("Blood Scrivener"), List.of(), 20);
        draw(scrivener, 2);
        checkpoint(scrivener, "scrivener", "settled");

        for (String name : List.of("Notion Thief", "Hullbreacher")) {
            Board board = fixture(List.of(), List.of(name), 20);
            board.game().getPhaseHandler().devModeSet(PhaseType.DRAW, board.actor());
            draw(board, 2);
            checkpoint(board, name.equals("Notion Thief") ? "thief" : "hullbreacher", "draw-step");
        }
        for (String label : List.of("default", "thief-first")) {
            Board board = fixture(List.of(THOUGHT), List.of("Notion Thief"), 20);
            if (label.equals("thief-first")) chooseFirst(board, "Notion Thief");
            draw(board, 1);
            checkpoint(board, "thief-order", label);
        }

        for (String label : List.of("empty", "discard", "second-chains")) {
            List<String> opposite = label.equals("second-chains")
                    ? List.of(CHAINS, "Magus of the Chains") : List.of(CHAINS);
            Board board = fixture(List.of(), opposite, 20);
            if (!label.equals("empty")) addCardToZone("Forest", board.actor(), ZoneType.Hand);
            draw(board, 1);
            checkpoint(board, "chains", label);
        }

        for (String label : List.of("dredge-first", "double-first")) {
            Board board = fixture(List.of(THOUGHT), List.of(), 20);
            addCardToZone("Greater Mossdog", board.actor(), ZoneType.Graveyard);
            finish(board.game());
            if (label.equals("double-first")) chooseFirst(board, THOUGHT);
            draw(board, 1);
            checkpoint(board, "dredge", label);
        }

        Board win = fixture(List.of(THOUGHT, "Laboratory Maniac"), List.of(), 1);
        draw(win, 1);
        checkpoint(win, "empty-library", "wins-inside-replacement");
        Board familiar = fixture(List.of("Obstinate Familiar"), List.of(), 1);
        draw(familiar, 1);
        draw(familiar, 1);
        checkpoint(familiar, "empty-library", "optional");
    }

    public static void main(String[] args) {
        try {
            var trace = new SingleDrawTrace();
            trace.initializeModel();
            trace.run();
            trace.runConundrum();
            trace.runJace();
            trace.runJaceAtTable();
            trace.runOrmos();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
