package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.mana.ManaAtom;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

public final class EntryManaTrace extends SimulationTest {
    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private void runEchoes() {
        for (String label : List.of("normal", "source-left", "token-left", "decline")) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().getFirst();
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            Card queen = addCard("Sliver Queen", actor);
            addCards("Plains", 2, actor);
            Card echoes = addCard("Mana Echoes", actor);
            finish(game);
            SpellAbility make = queen.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Token).findFirst().orElseThrow();
            make.setActivatingPlayer(actor);
            if (!ComputerUtil.playStack(make, actor, game)) throw new AssertionError("Expected Sliver Queen activation");
            game.getStack().resolveStack();
            finish(game);
            System.out.printf("TRACE entry-mana|queued-%s|%d|%d%n", label, actor.getManaPool().totalMana(), game.getStack().size());
            if (label.equals("source-left")) game.getAction().moveToGraveyard(echoes, null);
            if (label.equals("token-left")) {
                Card token = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
                game.getAction().moveToGraveyard(token, null);
            }
            finish(game);
            if (label.equals("decline")) {
                actor.runWithController(() -> game.getStack().resolveStack(), new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
                    @Override public boolean confirmTrigger(WrappedAbility ability) { return false; }
                });
            } else {
                game.getStack().resolveStack();
            }
            finish(game);
            System.out.printf("TRACE entry-mana|resolved-%s|%d|%d%n", label, actor.getManaPool().totalMana(), game.getStack().size());
        }
    }

    private void runFixedMana() {
        for (String name : List.of("Burning-Tree Emissary", "Priest of Gix", "Iridescent Tiger")) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().getFirst();
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            for (String land : List.of("Mountain", "Forest", "Swamp")) addCards(land, 5, actor);
            Card creature = addCardToZone(name, actor, ZoneType.Hand);
            finish(game);
            SpellAbility spell = creature.getFirstSpellAbility();
            spell.setActivatingPlayer(actor);
            if (!ComputerUtil.playStack(spell, actor, game)) throw new AssertionError("Expected to cast " + name);
            game.getStack().resolveStack();
            finish(game);
            if (game.getStack().size() != 1 || actor.getManaPool().totalMana() != 0) {
                throw new AssertionError("Expected a triggered ability before mana is added");
            }
            game.getStack().resolveStack();
            finish(game);
            List<String> counts = new ArrayList<>();
            for (byte color : ManaAtom.MANATYPES) {
                counts.add(Integer.toString(actor.getManaPool().getAmountOfColor(color)));
            }
            System.out.printf("TRACE entry-mana|fixed-%s|%s%n", name, String.join(",", counts));
        }
    }

    private void runBenchmark() {
        for (int batch = 0; batch < 9; batch++) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().getFirst();
            actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
                @Override public boolean confirmTrigger(WrappedAbility ability) { return true; }
            });
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            Card queen = addCard("Sliver Queen", actor);
            addCards("Plains", 2, actor);
            addCard("Mana Echoes", actor);
            finish(game);
            SpellAbility make = queen.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Token).findFirst().orElseThrow();
            make.setActivatingPlayer(actor);
            long start = System.nanoTime();
            for (int i = 0; i < 100; i++) {
                if (!ComputerUtil.playStack(make, actor, game)) throw new AssertionError("Expected Sliver Queen activation");
                game.getStack().resolveStack();
                finish(game);
                game.getStack().resolveStack();
                finish(game);
            }
            long elapsed = System.nanoTime() - start;
            long tokens = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
            int colorless = actor.getManaPool().getAmountOfColor((byte) ManaAtom.COLORLESS);
            int total = actor.getManaPool().totalMana();
            if (tokens != 100 || colorless != 4952 || total != 4952 || !game.getStack().isEmpty()) {
                throw new AssertionError(String.format("Expected 100 tokens, 4952 colorless mana and an empty stack, got %d tokens, %d colorless mana, %d total mana, %d stack items",
                        tokens, colorless, total, game.getStack().size()));
            }
            if (batch >= 2) System.out.printf("BENCH %d%n", elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            EntryManaTrace trace = new EntryManaTrace();
            trace.initializeModel();
            if (args.length == 1 && args[0].equals("--bench")) {
                trace.runBenchmark();
                return;
            }
            trace.runEchoes();
            trace.runFixedMana();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Sliver Queen + Mana Echoes");
            System.out.println("Java passed the original Sliver Queen + Mana Echoes combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
