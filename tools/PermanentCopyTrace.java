package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.spellability.SpellAbility;
import java.util.List;

/** Follow a single permanent through three stacked copy abilities and cleanup. */
public final class PermanentCopyTrace extends SimulationTest {
    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void state(Game game, int mirrorId, Card merfolk, String step) {
        Card mirror = game.findById(mirrorId);
        boolean anthem = mirror.getStaticAbilities().stream().anyMatch(ability -> ability.hasParam("AddPower"));
        System.out.printf("TRACE permanent-copy|%s|%s|%b|%b|%b|%b|%d|%d%n",
                step, mirror.getName(), anthem, !mirror.getReplacementEffects().isEmpty(),
                mirror.hasKeyword("Flying"), mirror.hasKeyword("Vigilance"), merfolk.getNetPower(),
                game.getStack().size());
    }

    private void run() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        player.setTeam(1);
        game.getPlayers().get(0).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        Card mirror = addCard("Mirage Mirror", player);
        Card lord = addCard("Lord of Atlantis", player);
        Card cove = addCard("Tranquil Cove", player);
        Card angel = addCard("Serra Angel", player);
        Card merfolk = addCard("Merfolk of the Pearl Trident", player);
        for (int i = 0; i < 6; i++) {
            addCard("Island", player);
        }
        finish(game);
        int mirrorId = mirror.getId();
        state(game, mirrorId, merfolk, "original");
        var activation = mirror.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility)
                .findFirst().orElseThrow();
        var controller = (PlayerControllerAi) player.getController();
        for (Card template : List.of(angel, cove, lord)) {
            var copy = activation.copy();
            copy.setActivatingPlayer(player);
            if (!controller.playWithRollback(copy, sa -> sa.getTargets().add(template))) {
                throw new AssertionError("Could not copy " + template.getName());
            }
            finish(game);
        }
        for (String step : List.of("lord", "cove", "angel")) {
            game.getStack().resolveStack();
            finish(game);
            state(game, mirrorId, merfolk, step);
        }
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP)) {
            throw new AssertionError("Could not advance to cleanup");
        }
        state(game, mirrorId, merfolk, "cleanup");
    }

    public static void main(String[] args) {
        try {
            var trace = new PermanentCopyTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
