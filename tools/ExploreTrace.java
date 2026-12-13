package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.replacement.ReplacementEffect;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.Map;

/** Drive the pinned Explore effect and Seasoned Dungeoneer through actual Forge triggers. */
public final class ExploreTrace extends SimulationTest {
    private Game fixture(String... topFirst) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        actor.setTeam(0);
        opponent.setTeam(1);
        actor.setLife(20, null);
        opponent.setLife(20, null);
        for (String name : topFirst) addCardToZone(name, actor, ZoneType.Library);
        for (int i = 0; i < 8; i++) addCardToZone("Mountain", opponent, ZoneType.Library);
        game.setStartingPlayer(actor);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private Card enter(Player player, String name) {
        Game game = player.getGame();
        Card host = game.getAction().moveToPlay(addCardToZone(name, player, ZoneType.Hand), null, AbilityKey.newMap());
        finish(game);
        return host;
    }

    private static PlayerControllerAi choices(Player player, boolean bury, Card explorer) {
        return choices(player, bury, explorer, null);
    }

    private static PlayerControllerAi choices(Player player, boolean bury, Card explorer, String replacement) {
        Game game = player.getGame();
        return new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> effects) {
                if (replacement != null) {
                    var preferred = effects.stream().filter(r -> r.getHostCard().getName().equals(replacement)).findFirst();
                    if (preferred.isPresent()) return preferred.get();
                }
                return super.chooseSingleReplacementEffect(effects);
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card display, Map<String, Object> params) {
                if (sa.getApi() == ApiType.Explore && params != null && params.containsKey("RevealedCard")) {
                    return bury;
                }
                return super.confirmAction(sa, mode, message, options, display, params);
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (explorer != null && ability.getApi() == ApiType.Pump && ability.usesTargeting()) {
                        ability.setActivatingPlayer(player);
                        ability.resetTargets();
                        if (!ability.canTarget(explorer)) throw new AssertionError("Illegal party explorer");
                        ability.getTargets().add(explorer);
                        if (!ComputerUtil.playStack(ability, player, game)) {
                            throw new AssertionError("Could not stack the Dungeoneer trigger");
                        }
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        };
    }

    private void basic() {
        for (String label : List.of("land", "keep", "bury", "empty")) {
            Game game = switch (label) {
                case "land" -> fixture("Forest");
                case "empty" -> fixture();
                default -> fixture("Grizzly Bears");
            };
            Player actor = game.getPlayers().getFirst();
            Card scout = enter(actor, "Cenote Scout");
            if (game.getStack().size() != 1) throw new AssertionError("Expected Explore on the stack");
            actor.runWithController(() -> resolve(game), choices(actor, label.equals("bury"), null));
            System.out.printf("TRACE explore|%s|%d|%d|%d|%d|%d%n", label,
                    actor.getCardsIn(ZoneType.Hand).size(), scout.getCounters(CounterEnumType.P1P1),
                    actor.getCardsIn(ZoneType.Library).size(), actor.getCardsIn(ZoneType.Graveyard).size(),
                    actor.getNumExploredThisTurn());
        }
    }

    private void twice() {
        Game game = fixture("Grizzly Bears", "Forest");
        Player actor = game.getPlayers().getFirst();
        Card walker = addCard("Wildgrowth Walker", actor);
        Card caravel = addCard("Shadowed Caravel", actor);
        finish(game);
        Card ranger = enter(actor, "Jadelight Ranger");
        actor.runWithController(() -> resolve(game), choices(actor, true, null));
        System.out.printf("TRACE explore|twice|%d|%d|%d|%d|%d%n", actor.getNumExploredThisTurn(),
                ranger.getCounters(CounterEnumType.P1P1), actor.getLife(),
                walker.getCounters(CounterEnumType.P1P1), caravel.getCounters(CounterEnumType.P1P1));
    }

    private void dungeoneer() {
        Game game = fixture("Grizzly Bears", "Forest", "Forest");
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        addCard("Mountain", actor);
        addCard("Forest", actor);
        addCard("Seasoned Dungeoneer", actor);
        Card wizard = addCard("Prodigal Pyromancer", actor), bear = addCard("Grizzly Bears", actor);
        Card pinger = addCard("Prodigal Pyromancer", opponent), giant = addCard("Hill Giant", opponent);
        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, actor, 1);
        Combat combat = new Combat(actor);
        phases.setCombat(combat);
        combat.addAttacker(wizard, opponent);
        combat.addAttacker(bear, opponent);
        finish(game);
        actor.runWithController(() -> {
            var params = AbilityKey.newMap();
            params.put(AbilityKey.Attackers, combat.getAttackers());
            params.put(AbilityKey.AttackingPlayer, actor);
            params.put(AbilityKey.AttackedTarget, List.of(opponent));
            game.getTriggerHandler().runTrigger(TriggerType.AttackersDeclared, params, false);
            finish(game);
            if (game.getStack().size() != 1) throw new AssertionError("Expected one Dungeoneer trigger");
            resolve(game);
        }, choices(actor, false, wizard));
        var ping = pinger.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.DealDamage).findFirst().orElseThrow();
        ping.setActivatingPlayer(opponent);
        if (ping.canTarget(wizard) || CombatUtil.canBlock(wizard, giant, combat)) {
            throw new AssertionError("Creature protection did not stop a target or blocker");
        }
        SpellAbility fight = addCardToZone("Pit Fight", actor, ZoneType.Hand).getFirstSpellAbility();
        fight.setActivatingPlayer(actor);
        fight.getTargets().add(wizard);
        fight.getSubAbility().getTargets().add(giant);
        phases.setPriority(actor);
        if (!ComputerUtil.playStack(fight, actor, game)) throw new AssertionError("Could not play Pit Fight");
        finish(game);
        resolve(game);
        System.out.printf("TRACE explore|dungeoneer|%d|%d|%d|%d%n", wizard.getCounters(CounterEnumType.P1P1),
                actor.getNumExploredThisTurn(), wizard.getDamage(), giant.getDamage());
    }

    private void trackers() {
        for (int count : List.of(1, 2)) {
            Game game = fixture("Grizzly Bears");
            Player actor = game.getPlayers().getFirst();
            for (int i = 0; i < count; i++) addCard("Topography Tracker", actor);
            finish(game);
            Card scout = enter(actor, "Cenote Scout");
            actor.runWithController(() -> resolve(game), choices(actor, false, null));
            System.out.printf("TRACE explore|trackers-%d|%d|%d%n", count,
                    actor.getNumExploredThisTurn(), scout.getCounters(CounterEnumType.P1P1));
        }
    }

    private void replacementOrder() {
        String scry = "Twists and Turns";
        String repeat = "Topography Tracker";
        for (String first : List.of(repeat, scry)) {
            Game game = fixture("Forest", "Forest", "Forest");
            Player actor = game.getPlayers().getFirst();
            addCard(repeat, actor);
            addCard(scry, actor);
            finish(game);
            enter(actor, "Cenote Scout");
            actor.runWithController(() -> resolve(game), choices(actor, false, null, first));
            int order = first.equals(repeat) ? 2 : 1;
            System.out.printf("TRACE explore|scries-%d|%d|%d|%d%n", order,
                    actor.getCardsIn(ZoneType.Hand).size(), actor.getNumExploredThisTurn(), actor.getScryThisTurn());
        }
    }

    public static void main(String[] args) {
        ExploreTrace trace = new ExploreTrace();
        trace.initializeModel();
        trace.basic();
        trace.twice();
        trace.dungeoneer();
        trace.trackers();
        trace.replacementOrder();
    }
}
