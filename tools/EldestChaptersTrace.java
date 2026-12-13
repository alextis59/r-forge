package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.function.Consumer;

public final class EldestChaptersTrace extends SimulationTest {
    private static final String SAGA = "The Eldest Reborn";

    private static void trace(Game game, Player player, Player opponent, String mode, String step) {
        var field = player.getCardsIn(ZoneType.Battlefield);
        int lore = field.stream().filter(c -> c.getName().equals(SAGA)).findFirst()
                .map(c -> c.getCounters(CounterEnumType.LORE)).orElse(0);
        Card returned = field.stream().filter(c -> c.getOwner().equals(opponent)).findFirst().orElse(null);
        String theirBoard = String.join(",", opponent.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> !c.isLand()).map(Card::getName).sorted().toList());
        System.out.printf("TRACE eldest-chapters|%s|%s|%d|%d|%s|%d|%s|%s|%s|%d%n",
                mode, step, game.getStack().size(), lore, returned == null ? "" : returned.getName(),
                returned == null ? 0 : returned.getCounters(CounterEnumType.LOYALTY), theirBoard,
                names(player, ZoneType.Graveyard), names(opponent, ZoneType.Graveyard),
                opponent.getCardsIn(ZoneType.Hand).size());
    }

    private static String names(Player player, ZoneType zone) {
        return String.join(",", player.getCardsIn(zone).stream().map(Card::getName).sorted().toList());
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Player player, Card card, Consumer<SpellAbility> choice) {
        var spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, choice)) {
            throw new AssertionError("Could not cast " + card.getName());
        }
    }

    private static void enterMain(Game game, Player player, int turn) {
        game.getPhaseHandler().devModeSet(PhaseType.DRAW, player, turn);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.MAIN1)) {
            throw new AssertionError("Could not advance to the next chapter");
        }
        finish(game);
    }

    private void run() {
        for (String mode : List.of("creature", "walker", "empty", "countered")) {
            Game game = initAndCreateGame();
            Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            player.setTeam(1);
            opponent.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            addCards("Swamp", 5, player);
            addCard("Island", opponent);
            addCardToZone("Forest", opponent, ZoneType.Hand);
            if (mode.equals("creature")) {
                addCard("Grizzly Bears", opponent);
            } else if (!mode.equals("empty")) {
                addCard("Jace Beleren", opponent)
                        .addCounterInternal(CounterEnumType.LOYALTY, 3, opponent, false, null, null);
            }
            play(player, addCardToZone(SAGA, player, ZoneType.Hand), null);
            resolve(game);
            trace(game, player, opponent, mode, "first");
            resolve(game);
            trace(game, player, opponent, mode, "after-first");
            enterMain(game, player, 2);
            trace(game, player, opponent, mode, "second");
            resolve(game);
            trace(game, player, opponent, mode, "after-second");
            enterMain(game, player, 3);
            trace(game, player, opponent, mode, "third");
            if (mode.equals("countered")) {
                SpellAbility chapter = game.getStack().peekAbility();
                play(opponent, addCardToZone("Stifle", opponent, ZoneType.Hand), sa -> sa.getTargets().add(chapter));
            }
            while (!game.getStack().isEmpty()) {
                resolve(game);
            }
            trace(game, player, opponent, mode, "after-third");
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new EldestChaptersTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
