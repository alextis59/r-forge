package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.List;

public final class ChosenTypeTrace extends SimulationTest {
    private Game fixture(String[] own, String[] other) {
        Game game = initAndCreateGame();
        Player p = actor(game), q = opponent(game);
        p.setTeam(1);
        q.setTeam(0);
        for (Player player : List.of(p, q)) {
            addCards("Plains", 10, player);
            addCards("Island", 4, player);
            addCards("Swamp", 6, player);
            addCard("Mountain", player);
            for (int i = 0; i < 8; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        for (String name : own) addCard(name, p);
        for (String name : other) addCard(name, q);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        finish(game);
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolveOne(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveOne(game);
    }

    private Card enter(Player p, String name) {
        Card card = addCardToZone(name, p, ZoneType.Hand);
        Game game = p.getGame();
        Card permanent = game.getAction().moveToPlay(card, p, null, AbilityKey.newMap());
        finish(game);
        return permanent;
    }

    private void announce(Player p, String name, GameObject target) {
        var spell = addCardToZone(name, p, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(spell, sa -> {
            if (target != null) sa.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + name);
        finish(p.getGame());
    }

    private static Card find(Player p, String name) {
        return p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void stats(Player p, String name, String step) {
        Card card = find(p, name);
        System.out.printf("TRACE chosen-type|%s|%s|%d|%d%n", step, name,
                card.getNetPower(), card.getNetToughness());
    }

    private static void charge(Player p, String step) {
        Card door = find(p, "Door of Destinies");
        System.out.printf("TRACE chosen-type|%s|%s|%d%n", step, door.getChosenType(),
                door.getCounters(CounterEnumType.CHARGE));
    }

    private static void total(Player p, String step) {
        long creatures = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count();
        System.out.printf("TRACE chosen-type|%s|%d|%d|%d%n", step, creatures,
                p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Graveyard).size());
    }

    private void permanents() {
        Game game = fixture(new String[]{"Grizzly Bears", "Grizzly Bears"},
                new String[]{"Grizzly Bears", "Goblin Guide", "Vedalken Orrery"});
        Player p = actor(game), q = opponent(game);
        enter(p, "Door of Destinies");
        charge(p, "original-choice");
        announce(p, "Universal Automaton", null);
        if (game.getStack().size() != 2) throw new AssertionError("Missing chosen-type cast trigger");
        resolveOne(game);
        charge(p, "changeling-on-stack");
        resolveOne(game);
        stats(p, "Universal Automaton", "changeling-on-board");
        stats(q, "Grizzly Bears", "before-control-change");

        announce(p, "Universal Automaton", null);
        announce(q, "Steal Artifact", find(p, "Door of Destinies"));
        resolveOne(game);
        charge(q, "after-control-change");
        resolve(game);
        charge(q, "counter-follows-source");
        stats(p, "Grizzly Bears", "lost-bonus");
        stats(q, "Grizzly Bears", "gained-bonus");

        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, q);
        announce(q, "Universal Automaton", null);
        if (game.getStack().size() != 2) throw new AssertionError("Missing new controller's trigger");
        Card door = game.getAction().moveToHand(find(q, "Door of Destinies"), null);
        game.getAction().moveToPlay(door, p, null, AbilityKey.newMap());
        finish(game);
        resolve(game);
        charge(p, "stale-trigger");
        stats(q, "Universal Automaton", "opponent-cast-resolved");

        enter(p, "Bloodline Pretender");
        enter(q, "Grizzly Bears");
        enter(p, "Goblin Guide");
        if (!game.getStack().isEmpty()) throw new AssertionError("Unrelated entry triggered");
        enter(p, "Universal Automaton");
        resolve(game);
        stats(p, "Bloodline Pretender", "matching-entry");
    }

    private void spells() {
        Game game = fixture(new String[]{"Grizzly Bears", "Universal Automaton"},
                new String[]{"Goblin Guide", "Darksteel Myr", "Grizzly Bears"});
        Player p = actor(game), q = opponent(game);
        announce(p, "Distant Melody", null);
        resolve(game);
        total(p, "draw-for-bear-and-changeling");
        announce(p, "Kindred Dominance", null);
        resolve(game);
        total(q, "destroy-other-types");
        p.getCardsIn(ZoneType.Battlefield).forEach(card -> card.setTapped(false));
        announce(p, "Crippling Fear", null);
        resolve(game);
        total(q, "zero-toughness-beats-indestructible");

        game = fixture(new String[0], new String[0]);
        p = actor(game);
        q = opponent(game);
        for (String name : List.of("Grizzly Bears", "Grizzly Bears", "Goblin Guide", "Universal Automaton")) {
            addCardToZone(name, p, ZoneType.Graveyard);
        }
        addCardToZone("Grizzly Bears", q, ZoneType.Graveyard);
        announce(p, "Bloodline Bidding", null);
        resolve(game);
        total(p, "return-matching-graveyard-cards");
        total(q, "leave-opposing-graveyard-alone");
    }

    private void attacksAndCosts() {
        Game game = fixture(new String[]{"Grizzly Bears", "Universal Automaton", "Gray Ogre"}, new String[0]);
        Player p = actor(game), q = opponent(game);
        Card discovery = enter(p, "Kindred Discovery");
        enter(q, "Bear Cub");
        if (!game.getStack().isEmpty()) throw new AssertionError("Opponent's creature triggered Discovery");
        enter(p, "Bear Cub");
        resolve(game);
        total(p, "discovery-matching-entry");

        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
        Combat combat = new Combat(p);
        phases.setCombat(combat);
        game.getTriggerHandler().resetActiveTriggers();
        for (String name : List.of("Grizzly Bears", "Universal Automaton", "Gray Ogre")) {
            Card attacker = find(p, name);
            combat.addAttacker(attacker, q);
            attacker.setTapped(true);
            CombatUtil.checkDeclaredAttacker(game, attacker, combat, true);
        }
        finish(game);
        if (game.getStack().size() != 2) throw new AssertionError("Expected two attack triggers");
        game.getAction().moveToGraveyard(discovery, null);
        resolve(game);
        total(p, "discovery-attack-triggers-survive-source");

        game = fixture(new String[]{"Hill Giant"}, new String[0]);
        p = actor(game);
        q = opponent(game);
        enter(p, "Urza's Incubator");
        for (Player player : List.of(p, q)) {
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            announce(player, "Hill Giant", null);
            resolve(game);
            long tapped = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isLand)
                    .filter(Card::isTapped).count();
            String side = player == p ? "controller" : "opponent";
            System.out.printf("TRACE chosen-type|incubator-%s-lands-tapped|%d%n", side, tapped);
        }
    }

    public static void main(String[] args) {
        try {
            ChosenTypeTrace trace = new ChosenTypeTrace();
            trace.initializeModel();
            trace.permanents();
            trace.spells();
            trace.attacksAndCosts();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
