package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class TargetTriggerTrace extends SimulationTest {
    private Game setup() {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        player.setTeam(1);
        opponent.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        return game;
    }

    private static void play(SpellAbility ability, Player player, Card target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, sa -> {
            if (target != null) {
                var targeting = sa;
                while (!targeting.usesTargeting() && targeting.getSubAbility() != null) {
                    targeting = targeting.getSubAbility();
                }
                if (!targeting.usesTargeting()) {
                    throw new AssertionError("Expected targeting on " + sa);
                }
                targeting.resetTargets();
                targeting.getTargets().add(target);
            }
        })) {
            throw new AssertionError("Could not play " + ability);
        }
        finish(player.getGame());
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElse(null);
    }

    private static void state(Game game, String step) {
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        Card bear = find(opponent, "Grizzly Bears"), giant = find(opponent, "Bonecrusher Giant");
        System.out.printf("TRACE target-trigger|%s|%d|%d|%d|%d|%b|%b|%d|%d%n",
                step, game.getStack().size(), player.getLife(), opponent.getLife(),
                player.getCardsIn(ZoneType.Exile).size(), find(player, "Bonecrusher Giant") != null,
                bear != null, bear == null ? 0 : bear.getCounters(CounterEnumType.SHIELD),
                giant == null ? 0 : giant.getDamage());
    }

    private void stomp() {
        Game game = setup();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        addCards("Mountain", 7, player);
        Card bear = addCard("Grizzly Bears", opponent);
        bear.addCounterInternal(CounterEnumType.SHIELD, 1, opponent, false, null, null);
        Card giant = addCardToZone("Bonecrusher Giant", player, ZoneType.Hand);
        finish(game);
        var adventure = giant.getAllPossibleAbilities(player, false).stream()
                .filter(SpellAbility::isAdventure).findFirst().orElseThrow();
        play(adventure, player, bear);
        state(game, "stomp-stack");
        resolve(game);
        state(game, "stomp-exile");
        Card exiled = player.getCardsIn(ZoneType.Exile).getFirst();
        var front = exiled.getAllPossibleAbilities(player, false).stream()
                .filter(sa -> sa.isSpell() && sa.getMayPlay() != null).findFirst().orElseThrow();
        play(front, player, null);
        resolve(game);
        state(game, "stomp-recast");
    }

    private void giant() {
        Game game = setup();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        addCards("Mountain", 2, player);
        addCard("Mountain", opponent);
        Card pinger = addCard("Prodigal Sorcerer", player);
        pinger.setSickness(false);
        Card giant = addCard("Bonecrusher Giant", opponent);
        Card playerShock = addCardToZone("Shock", player, ZoneType.Hand);
        Card opponentShock = addCardToZone("Shock", opponent, ZoneType.Hand);
        finish(game);
        var ping = pinger.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility)
                .findFirst().orElseThrow();
        play(ping, player, giant);
        resolve(game);
        state(game, "giant-ability");
        play(opponentShock.getFirstSpellAbility(), opponent, giant);
        resolve(game);
        state(game, "giant-own-spell");
        play(playerShock.getFirstSpellAbility(), player, giant);
        state(game, "giant-opposing-stack");
        game.getAction().moveToHand(giant, null);
        resolve(game);
        state(game, "giant-left");
    }

    public static void main(String[] args) {
        try {
            var trace = new TargetTriggerTrace();
            trace.initializeModel();
            trace.stomp();
            trace.giant();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
