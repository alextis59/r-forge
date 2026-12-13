package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.card.GamePieceType;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class EntryLimitTrace extends SimulationTest {
    private static final String KILI = "Kíli the Resourceful";

    private Game fixture(String[] own, String[] other) {
        Game game = initAndCreateGame();
        Player p = actor(game), q = opponent(game);
        p.setTeam(1);
        q.setTeam(0);
        for (Player player : List.of(p, q)) {
            addCards("Plains", 6, player);
            addCards("Forest", 3, player);
            addCards("Island", 2, player);
            addCard("Swamp", player);
            for (int i = 0; i < 4; i++) addCardToZone("Forest", player, ZoneType.Library);
        }
        for (String name : own) addCard(name, p);
        for (String name : other) addCard(name, q);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        finish(game);
        for (Player player : List.of(p, q)) player.getZone(ZoneType.Battlefield).resetCardsAddedThisTurn();
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private static Card find(Player p, String name) {
        return p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void trace(Game game, String scenario, String step) {
        Player p = actor(game), q = opponent(game);
        var board = p.getCardsIn(ZoneType.Battlefield);
        int counters = board.stream().filter(c -> List.of("Elvish Archivist", "Cloakwood Swarmkeeper").contains(c.getName()))
                .mapToInt(c -> c.getCounters(CounterEnumType.P1P1)).sum();
        long tokens = board.stream().filter(Card::isToken).count();
        System.out.printf("TRACE entry-limits|%s|%s|%d|%d|%d|%d|%d%n", scenario, step, game.getStack().size(),
                p.getCardsIn(ZoneType.Hand).size(), q.getCardsIn(ZoneType.Hand).size(), tokens, counters);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcing a trigger can itself produce a trigger.
        }
    }

    private static void resolveOne(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveOne(game);
    }

    private void cast(Player p, String name, GameObject target) {
        var spell = addCardToZone(name, p, ZoneType.Hand).getFirstSpellAbility();
        announce(p, spell, target);
        resolveOne(p.getGame());
    }

    private static void announce(Player p, SpellAbility spell, GameObject target) {
        spell.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(spell, sa -> {
            if (target != null) sa.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + spell);
    }

    private void enter(Player p, String name) {
        var card = addCardToZone(name, p, ZoneType.Hand);
        var game = p.getGame();
        game.getAction().moveToPlay(card, p, null, AbilityKey.newMap());
        finish(game);
    }

    private void kili() {
        Game game = fixture(new String[]{KILI, "Panharmonicon"}, new String[]{});
        Player p = actor(game), q = opponent(game);
        enter(p, "Fellwar Stone");
        enter(p, "Bonesplitter");
        trace(game, "kili", "first");
        cast(q, "Stifle", game.getStack().peekAbility());
        enter(p, "Vulshok Morningstar");
        trace(game, "kili", "countered-then-capped");

        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.END_OF_TURN, p);
        if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))) {
            throw new AssertionError("Could not advance to the next turn");
        }
        enter(p, "Loxodon Warhammer");
        resolve(game);
        trace(game, "kili", "next-turn");
        Card host = game.getAction().moveToHand(find(p, KILI), null);
        game.getAction().moveToPlay(host, p, null, AbilityKey.newMap());
        finish(game);
        enter(p, "Accorder's Shield");
        resolve(game);
        trace(game, "kili", "new-visit");
    }

    private void kiliControl() {
        Game game = fixture(new String[]{KILI}, new String[]{"Vedalken Orrery"});
        Player p = actor(game), q = opponent(game);
        enter(p, "Bonesplitter");
        resolve(game);
        cast(q, "Control Magic", find(p, KILI));
        if (find(q, KILI).getController() != q) throw new AssertionError("Kíli did not change controllers");
        enter(q, "Vulshok Morningstar");
        trace(game, "kili-control", "kept-count");
    }

    private void groups() {
        Game game = fixture(new String[]{"Elvish Archivist", "Welcoming Vampire", "Panharmonicon"}, new String[]{});
        Player p = actor(game);
        cast(p, "Servo Exhibition", null);
        trace(game, "group", "two-servos");
        resolve(game);
        trace(game, "group", "first-effects");
        cast(p, "Glorious Anthem", null);
        resolve(game);
        trace(game, "group", "independent-enchantment");
        cast(p, "Servo Exhibition", null);
        trace(game, "group", "second-pair-capped");

        game = fixture(new String[]{"Welcoming Vampire", "Panharmonicon"}, new String[]{"Torpor Orb"});
        p = actor(game);
        cast(p, "Servo Exhibition", null);
        trace(game, "disabled", "first");
        game.getAction().moveToGraveyard(find(opponent(game), "Torpor Orb"), null);
        cast(p, "Raise the Alarm", null);
        resolve(game);
        trace(game, "disabled", "after-orb");

        game = fixture(new String[]{"Cloakwood Swarmkeeper", "Panharmonicon"}, new String[]{});
        p = actor(game);
        cast(p, "Servo Exhibition", null);
        trace(game, "uncapped-group", "doubled-event");
        resolve(game);
        trace(game, "uncapped-group", "resolved");

        game = fixture(new String[]{"Mechan Assembler", "Panharmonicon"}, new String[]{});
        enter(actor(game), "Fellwar Stone");
        resolve(game);
        trace(game, "assembler", "one-token");
    }

    private static void optionalDraw(Player p, boolean accept) {
        p.dangerouslySetController(new PlayerControllerAi(p.getGame(), p, p.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return ability.getWrappedAbility().getApi() == ApiType.Draw
                        ? accept : super.confirmTrigger(ability);
            }
        });
    }

    private void draws() {
        Game game = fixture(new String[]{"Kavu Lair", "Elemental Bond", "Soul of the Harvest"}, new String[]{});
        Player p = actor(game);
        enter(opponent(game), "Rumbling Baloth");
        resolve(game);
        trace(game, "draw", "opponent-enters");

        cast(p, "Raise the Alarm", null);
        optionalDraw(p, false);
        enter(p, "Grizzly Bears");
        resolve(game);
        trace(game, "draw", "declined");
        optionalDraw(p, true);
        enter(p, "Rumbling Baloth");
        resolve(game);
        trace(game, "draw", "accepted");
    }

    private static void traceCondition(Game game, String scenario, String step) {
        Player p = actor(game), q = opponent(game);
        String exile = String.join(",", q.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().toList());
        System.out.printf("TRACE entry-conditions|%s|%s|%d|%d|%d|%d|%s%n", scenario, step, game.getStack().size(),
                p.getCardsIn(ZoneType.Hand).size(), q.getCardsIn(ZoneType.Hand).size(), q.getLife(), exile);
    }

    private void names() {
        Game game = fixture(new String[]{"Guardian Project"}, new String[]{"Grizzly Bears"});
        Player p = actor(game);
        enter(p, "Grizzly Bears");
        traceCondition(game, "project", "opposing-copy");
        addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
        resolve(game);
        traceCondition(game, "project", "same-name-moved-to-graveyard");

        enter(p, "Grizzly Bears");
        if (!game.getStack().isEmpty()) throw new AssertionError("Queued a same-name trigger");
        enter(p, "Silvercoat Lion");
        game.getAction().moveToHand(find(p, "Silvercoat Lion"), null);
        resolve(game);
        traceCondition(game, "project", "entrant-bounced");

        var face = addCardToZone("Battering Craghorn", p, ZoneType.Hand);
        addCardToZone("Battering Craghorn", p, ZoneType.Graveyard);
        var spell = face.getSpellAbilities().stream().filter(SpellAbility::isCastFaceDown).findFirst().orElseThrow();
        announce(p, spell, null);
        resolve(game);
        traceCondition(game, "project", "face-down");
    }

    private void conundrum() {
        Game game = fixture(new String[]{"Confounding Conundrum"}, new String[]{});
        Player q = opponent(game);
        enter(q, "Mountain");
        traceCondition(game, "conundrum", "first-land");
        game.getAction().moveToGraveyard(find(q, "Mountain"), null);
        enter(q, "Mountain");
        traceCondition(game, "conundrum", "second-land");
        resolve(game);
        traceCondition(game, "conundrum", "bounced");
    }

    private void simultaneousLands() {
        Game game = fixture(new String[]{"Tunnel Ignus"}, new String[]{});
        Player q = opponent(game);
        addCardToZone("Mountain", q, ZoneType.Graveyard);
        addCardToZone("Swamp", q, ZoneType.Graveyard);
        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.MAIN1, q);
        cast(q, "Splendid Reclamation", null);
        traceCondition(game, "tunnel", "simultaneous");
        resolve(game);
        traceCondition(game, "tunnel", "resolved");
        phases.devModeSet(PhaseType.END_OF_TURN, q);
        if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))) {
            throw new AssertionError("Could not advance past cleanup");
        }
        enter(q, "Mountain");
        traceCondition(game, "tunnel", "new-turn");
    }

    private void exileAndDraw() {
        Game game = fixture(new String[]{"Sire of Stagnation"}, new String[]{});
        Player q = opponent(game);
        q.getZone(ZoneType.Library).setCards(List.of());
        for (String name : List.of("Forest", "Plains", "Island")) addCardToZone(name, q, ZoneType.Library);
        enter(q, "Mountain");
        traceCondition(game, "sire", "announced");
        resolve(game);
        traceCondition(game, "sire", "first-exile");
        enter(q, "Forest");
        resolve(game);
        traceCondition(game, "sire", "short-library");
    }

    private void graveyard() {
        Game game = fixture(new String[]{"River Kelpie"}, new String[]{});
        Player p = actor(game), q = opponent(game);
        cast(q, "Think Twice", null);
        var drawn = q.getCardsIn(ZoneType.Graveyard).getFirst();
        var flashback = drawn.getAllPossibleAbilities(q, false).stream().filter(SpellAbility::isFlashback).findFirst().orElseThrow();
        announce(q, flashback, null);
        finish(game);
        traceCondition(game, "kelpie", "flashback-announced");
        resolve(game);
        traceCondition(game, "kelpie", "flashback-resolved");

        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, q);
        Card buried = addCardToZone("Grizzly Bears", q, ZoneType.Graveyard);
        cast(q, "Reanimate", buried);
        resolve(game);
        traceCondition(game, "kelpie", "another-entrant");

        addCard("Mountain", q);
        cast(q, "Lightning Bolt", find(p, "River Kelpie"));
        traceCondition(game, "kelpie", "persist-announced");
        resolve(game);
        traceCondition(game, "kelpie", "persisted");
    }

    private static String names(Player p, ZoneType zone) {
        return String.join(",", p.getCardsIn(zone).stream()
                .filter(c -> zone != ZoneType.Battlefield || !c.isLand())
                .map(c -> c.getName() + (c.isToken() ? "*" : "")).sorted().toList());
    }

    private static void traceNamed(Game game, String scenario, String step) {
        Player p = actor(game), q = opponent(game);
        System.out.printf("TRACE named-groups|%s|%s|%d|%s|%s|%s|%s%n", scenario, step, game.getStack().size(),
                names(p, ZoneType.Battlefield), names(q, ZoneType.Battlefield),
                names(p, ZoneType.Exile), names(q, ZoneType.Exile));
    }

    private void pulse() {
        for (boolean leaves : List.of(false, true)) {
            Game game = fixture(new String[]{"Grizzly Bears", "Lightning Greaves"}, new String[]{"Grizzly Bears"});
            Player p = actor(game), q = opponent(game);
            find(p, "Lightning Greaves").attachToEntity(find(p, "Grizzly Bears"), null, false);
            finish(game);
            Card target = find(q, "Grizzly Bears");
            SpellAbility pulse = addCardToZone("Maelstrom Pulse", p, ZoneType.Hand).getFirstSpellAbility();
            announce(p, pulse, target);
            if (!leaves) traceNamed(game, "pulse", "announced");
            if (leaves) game.getAction().moveToHand(target, null);
            else enter(q, "Grizzly Bears");
            resolve(game);
            traceNamed(game, "pulse", leaves ? "illegal-target" : "resolved");
        }
    }

    private void truthAndAshes() {
        Game game = fixture(new String[]{}, new String[]{});
        Player p = actor(game), q = opponent(game);
        cast(p, "Raise the Alarm", null);
        cast(q, "Raise the Alarm", null);
        Card soldier = q.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
        cast(p, "Echoing Truth", soldier);
        traceNamed(game, "truth", "tokens-returned");

        game = fixture(new String[]{"Grizzly Bears"}, new String[]{"Grizzly Bears", "Grizzly Bears"});
        p = actor(game);
        q = opponent(game);
        Card target = find(q, "Grizzly Bears");
        for (Player who : List.of(p, q)) addCard("Grizzly Bears", who).setGamePieceType(GamePieceType.TOKEN);
        finish(game);
        cast(p, "Legions to Ashes", target);
        traceNamed(game, "ashes", "only-the-opponents-tokens");
    }

    private static void traceNamedFollowup(Game game, String scenario, String step) {
        Player p = actor(game), q = opponent(game);
        long clues = q.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Clue")).count();
        System.out.printf("TRACE named-groups|%s|%s|%s|%s|%s|%s|%d|%d%n", scenario, step,
                names(p, ZoneType.Hand), names(q, ZoneType.Hand), names(p, ZoneType.Graveyard),
                names(q, ZoneType.Graveyard), clues, game.getStack().size());
    }

    private void echoingPumps() {
        Game game = fixture(new String[]{"Grizzly Bears", "Lightning Greaves"}, new String[]{"Grizzly Bears"});
        Player p = actor(game), q = opponent(game);
        find(p, "Lightning Greaves").attachToEntity(find(p, "Grizzly Bears"), null, false);
        finish(game);
        SpellAbility courage = addCardToZone("Echoing Courage", p, ZoneType.Hand).getFirstSpellAbility();
        announce(p, courage, find(q, "Grizzly Bears"));
        enter(q, "Grizzly Bears");
        resolve(game);
        List<String> bears = game.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Grizzly Bears"))
                .map(c -> c.getNetPower() + "/" + c.getNetToughness()).sorted().toList();
        System.out.printf("TRACE named-groups|courage|buffed|%s%n", String.join(",", bears));

        game = fixture(new String[]{"Grizzly Bears", "Lightning Greaves", "Darksteel Plate"},
                new String[]{"Grizzly Bears", "Silvercoat Lion"});
        p = actor(game);
        q = opponent(game);
        for (String equipment : List.of("Darksteel Plate", "Lightning Greaves")) {
            find(p, equipment).attachToEntity(find(p, "Grizzly Bears"), null, false);
        }
        finish(game);
        cast(p, "Echoing Decay", find(q, "Grizzly Bears"));
        traceNamed(game, "decay", "only-the-bears-die");
        traceNamedFollowup(game, "decay", "graveyards");
    }

    private void winnow() {
        for (String step : List.of("unique", "shared", "illegal-target")) {
            String[] own = step.equals("unique") ? new String[]{} : new String[]{"Grizzly Bears"};
            Game game = fixture(own, new String[]{"Grizzly Bears"});
            Player p = actor(game), q = opponent(game);
            Card target = find(q, "Grizzly Bears");
            announce(p, addCardToZone("Winnow", p, ZoneType.Hand).getFirstSpellAbility(), target);
            if (step.equals("illegal-target")) game.getAction().moveToHand(target, null);
            resolve(game);
            traceNamedFollowup(game, "winnow", step);
        }
    }

    private void declaration() {
        Game game = fixture(new String[]{"Grizzly Bears"},
                new String[]{"Grizzly Bears", "Grizzly Bears", "Cloakwood Swarmkeeper", "Doubling Season"});
        Player p = actor(game), q = opponent(game);
        Card target = find(q, "Grizzly Bears");
        addCard("Grizzly Bears", q).setGamePieceType(GamePieceType.TOKEN);
        finish(game);
        cast(p, "Declaration in Stone", target);
        traceNamedFollowup(game, "declaration", "two-investigations-with-doubling");
        traceNamed(game, "declaration", "exiled");
        resolve(game);
        Card clue = q.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Clue")).findFirst().orElseThrow();
        SpellAbility draw = clue.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.Draw)
                .findFirst().orElseThrow();
        announce(q, draw, null);
        resolve(game);
        traceNamedFollowup(game, "declaration", "clue-paid-and-resolved");
    }

    private void legionsEnd() {
        Game game = fixture(new String[]{"Grizzly Bears"},
                new String[]{"Grizzly Bears", "Grizzly Bears", "Rumbling Baloth"});
        Player p = actor(game), q = opponent(game);
        for (Player who : List.of(p, q)) {
            for (ZoneType zone : List.of(ZoneType.Hand, ZoneType.Graveyard)) {
                for (String card : List.of("Grizzly Bears", "Silvercoat Lion")) addCardToZone(card, who, zone);
            }
        }
        cast(p, "Legion's End", find(q, "Grizzly Bears"));
        traceNamed(game, "legions-end", "exiled");
        traceNamedFollowup(game, "legions-end", "remaining-zones");
    }

    private void investigate() {
        Game game = fixture(new String[]{}, new String[]{"Darksteel Myr"});
        Player p = actor(game), q = opponent(game);
        enter(q, "Jace Beleren");
        cast(p, "Fateful Absence", find(q, "Jace Beleren"));
        traceNamedFollowup(game, "absence", "walker-destroyed");
        cast(p, "Fateful Absence", find(q, "Darksteel Myr"));
        traceNamedFollowup(game, "absence", "indestructible");

        game = fixture(new String[]{"Cloakwood Swarmkeeper"}, new String[]{});
        p = actor(game);
        q = opponent(game);
        announce(q, addCardToZone("Raise the Alarm", q, ZoneType.Hand).getFirstSpellAbility(), null);
        cast(p, "Confirm Suspicions", game.getStack().peekAbility());
        traceNamed(game, "suspicions", "three-investigations");
        traceNamedFollowup(game, "suspicions", "countered-spell");
    }

    public static void main(String[] args) {
        try {
            var trace = new EntryLimitTrace();
            trace.initializeModel();
            if (args.length > 0 && args[0].equals("conditions")) {
                trace.names();
                trace.conundrum();
                trace.simultaneousLands();
                trace.exileAndDraw();
                trace.graveyard();
            } else if (args.length > 0 && args[0].equals("named")) {
                trace.pulse();
                trace.truthAndAshes();
                trace.echoingPumps();
                trace.winnow();
                trace.declaration();
                trace.legionsEnd();
                trace.investigate();
            } else {
                trace.kili();
                trace.kiliControl();
                trace.groups();
                trace.draws();
            }
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
