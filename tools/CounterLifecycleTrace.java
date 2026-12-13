package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.TreeMap;
import java.util.function.Consumer;
import java.util.stream.Collectors;

public final class CounterLifecycleTrace extends SimulationTest {
    private static final String MOUSER = "Big Mother Mouser";

    private Game fixture() {
        Game game = initAndCreateGame();
        actor(game).setTeam(1);
        opponent(game).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor(game));
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty()) resolve(game);
    }

    private int cast(Player player, String name, int x, Consumer<SpellAbility> choice) {
        var cast = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        cast.setActivatingPlayer(player);
        if (x != 0) cast.setXManaCostPaid(x);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(cast, ability -> {
            if (x != 0) ability.setXManaCostPaid(x);
            choice.accept(ability);
        })) throw new AssertionError("Could not cast " + name);
        finish(player.getGame());
        return cast.getHostCard().getId();
    }

    private static void attack(Game game, Card attacker) {
        Player player = actor(game), other = opponent(game);
        var combat = new Combat(player);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, player);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(attacker, other);
        attacker.setTapped(true);
        CombatUtil.checkDeclaredAttacker(game, attacker, combat, true);
        finish(game);
    }

    private void destroy(Game game, Card creature) {
        Player other = opponent(game);
        addCards("Swamp", 3, other);
        cast(other, "Murder", 0, ability -> ability.getTargets().add(creature));
        resolve(game);
    }

    private static String tokens(Player player) {
        var counts = new TreeMap<String, Integer>();
        for (Card card : player.getCardsIn(ZoneType.Battlefield)) {
            if (card.isToken()) counts.merge(card.getName(), 1, Integer::sum);
        }
        return counts.entrySet().stream().map(e -> e.getKey() + "=" + e.getValue())
                .collect(Collectors.joining(","));
    }

    private static void trace(Game game, String scenario, String step, int id) {
        Card found = game.findById(id);
        Card live = found != null && found.isInZone(ZoneType.Battlefield) ? found : null;
        String counters = live == null ? "-" : live.getCounters(CounterEnumType.P1P1) + "/"
                + live.getCounters(CounterEnumType.M1M1) + "/" + live.getNumAllCounters();
        System.out.printf("TRACE counter-lifecycle|%s|%s|%d|%s|%s|%s|%s%n",
                scenario, step, game.getStack().size(), found == null ? "-" : found.getZone().getZoneType(),
                counters, tokens(actor(game)), tokens(opponent(game)));
    }

    private void mouser() {
        for (String scenario : List.of("normal", "doubled", "countered", "died", "blinked", "stolen", "exiled")) {
            Game game = fixture();
            Player player = actor(game), other = opponent(game);
            addCards("Plains", 4, player);
            addCard("Fervor", player);
            if (scenario.equals("doubled") || scenario.equals("stolen")) addCard("Doubling Season", player);
            if (scenario.equals("exiled")) addCard("Rest in Peace", other);
            int id = cast(player, MOUSER, 0, ability -> {});
            resolve(game);
            Card mouser = game.findById(id);
            trace(game, scenario, "entered", id);
            attack(game, mouser);
            trace(game, scenario, "attacking", id);
            switch (scenario) {
                case "countered" -> {
                    addCard("Island", other);
                    SpellAbility trigger = game.getStack().peekAbility();
                    cast(other, "Stifle", 0, ability -> ability.getTargets().add(trigger));
                }
                case "died" -> destroy(game, mouser);
                case "blinked" -> {
                    Card moved = game.getAction().moveToHand(mouser, null);
                    game.getAction().moveToPlay(moved, player, null, forge.game.ability.AbilityKey.newMap());
                }
                case "stolen" -> {
                    addCards("Island", 4, other);
                    addCard("Vedalken Orrery", other);
                    cast(other, "Steal Artifact", 0, ability -> ability.getTargets().add(mouser));
                }
                default -> { }
            }
            finish(game);
            drain(game);
            trace(game, scenario, "after-attack", id);
            Card surviving = game.findById(id);
            if (surviving.isInZone(ZoneType.Battlefield)) {
                destroy(game, surviving);
                trace(game, scenario, "departed", id);
                drain(game);
                trace(game, scenario, "after-death", id);
            }
        }
    }

    private void otherCounters() {
        Game game = fixture();
        Player player = actor(game);
        addCards("Plains", 4, player);
        int id = cast(player, "Hangarback Walker", 2, ability -> {});
        resolve(game);
        trace(game, "hangarback", "entered", id);
        destroy(game, game.findById(id));
        drain(game);
        trace(game, "hangarback", "after-death", id);

        game = fixture();
        player = actor(game);
        Card owl = addCard("Jötun Owl Keeper", player);
        owl.addCounterInternal(CounterEnumType.AGE, 2, player, false, null, null);
        destroy(game, owl);
        drain(game);
        trace(game, "owl", "after-death", owl.getId());

        game = fixture();
        player = actor(game);
        addCard("Felisa, Fang of Silverquill", player);
        Card bear = addCard("Grizzly Bears", player);
        bear.addCounterInternal(CounterEnumType.P1P1, 2, player, false, null, null);
        bear.addCounterInternal(CounterEnumType.STUN, 1, player, false, null, null);
        trace(game, "felisa", "before-death", bear.getId());
        destroy(game, bear);
        drain(game);
        trace(game, "felisa", "after-death", bear.getId());
    }

    private void seismic() {
        Game game = fixture();
        Player player = actor(game), other = opponent(game);
        addCards("Forest", 4, other);
        addCard("Vedalken Orrery", other);
        Card bear = addCard("Grizzly Bears", player);
        int aura = cast(other, "Seismic Tutelage", 0, ability -> ability.getTargets().add(bear));
        resolve(game);
        trace(game, "seismic", "announced-entry", bear.getId());
        resolve(game);
        trace(game, "seismic", "after-entry", bear.getId());
        attack(game, bear);
        trace(game, "seismic", "announced-attack", bear.getId());
        game.getAction().moveToHand(game.findById(aura), null);
        finish(game);
        resolve(game);
        trace(game, "seismic", "after-aura-left", bear.getId());
    }

    public static void main(String[] args) {
        try {
            var trace = new CounterLifecycleTrace();
            trace.initializeModel();
            trace.mouser();
            trace.otherCounters();
            trace.seismic();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
