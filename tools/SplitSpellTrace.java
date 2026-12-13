package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class SplitSpellTrace extends SimulationTest {
    private static void trace(Game game, int cardId, Card island, Card goblin, String step) {
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        Card split = game.findById(cardId);
        System.out.printf("TRACE split-spell|%s|%s|%s|%d|%d|%b|%b|%d|%d%n",
                step, game.getZoneOf(split).getZoneType().name(), split.getName(), split.getCMC(),
                opponent.getLife(), game.getZoneOf(goblin).is(ZoneType.Battlefield), island.isTapped(),
                player.getCardsIn(ZoneType.Hand).size(), player.getCardsIn(ZoneType.Library).size());
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private void run(boolean fire) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        player.setTeam(1);
        opponent.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN2, player);
        addCard(fire ? "Mountain" : "Island", player);
        addCard("Plains", player);
        Card island = addCard("Island", opponent);
        Card goblin = addCard("Raging Goblin", opponent);
        for (int i = 0; i < 6; i++) {
            addCardToZone("Forest", player, ZoneType.Library);
        }
        Card split = addCardToZone("Fire // Ice", player, ZoneType.Hand);
        int id = split.getId();
        String face = fire ? "Fire" : "Ice";
        String marker = fire ? "fire" : "ice";
        finish(game);
        trace(game, id, island, goblin, marker + "-hand");
        var spell = split.getAllPossibleAbilities(player, false).stream().filter(SpellAbility::isSpell)
                .filter(sa -> sa.getCardState().getName().equals(face)).findFirst().orElseThrow();
        spell.setActivatingPlayer(player);
        boolean cast = ((PlayerControllerAi) player.getController()).playWithRollback(spell, sa -> {
            sa.resetTargets();
            if (fire) {
                sa.getTargets().add(goblin);
                sa.addDividedAllocation(goblin, 1);
                sa.getTargets().add(opponent);
                sa.addDividedAllocation(opponent, 1);
            } else {
                sa.getTargets().add(island);
            }
        });
        if (!cast) {
            throw new AssertionError("Could not cast " + face);
        }
        finish(game);
        trace(game, id, island, goblin, marker + "-stack");
        game.getStack().resolveStack();
        finish(game);
        trace(game, id, island, goblin, marker + "-graveyard");
    }

    public static void main(String[] args) {
        try {
            var trace = new SplitSpellTrace();
            trace.initializeModel();
            trace.run(true);
            trace.run(false);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
