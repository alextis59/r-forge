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
import java.util.List;

public final class ActivationCopyTrace extends SimulationTest {
    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void play(Game game, Player actor, SpellAbility ability) {
        ability.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(ability, actor, game)) throw new AssertionError("Cannot play " + ability);
        finish(game);
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("Expected an object on the stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void trace(Game game, Player actor, Card rock, String label) {
        System.out.printf("TRACE activation-copy|%s|%b|%d|%d%n", label, rock.isTapped(),
                actor.getManaPool().totalMana(), game.getStack().size());
    }

    private void runMonolith(String label) {
        boolean twoRings = label.equals("twice");
        boolean countered = label.equals("countered");
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card rock = addCard(twoRings ? "Grim Monolith" : "Basalt Monolith", actor);
        Card rings = addCard("Rings of Brighthearth", actor);
        if (twoRings) addCard("Rings of Brighthearth", actor);
        addCards("Plains", twoRings ? 3 : 2, actor);
        Card stifle = countered ? addCardToZone("Stifle", opponent, ZoneType.Hand) : null;
        if (countered) addCard("Island", opponent);
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            private int offers;
            @Override public boolean confirmTrigger(WrappedAbility ability) {
                return !twoRings || ++offers == 2;
            }
        });
        finish(game);
        SpellAbility mana = rock.getManaAbilities().getFirst();
        SpellAbility untap = rock.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Untap).findFirst().orElseThrow();
        play(game, actor, mana);
        if (label.equals("normal")) trace(game, actor, rock, "mana");
        play(game, actor, untap);
        if (label.equals("normal")) trace(game, actor, rock, "trigger");
        if (countered) {
            var stack = game.getStack().iterator();
            stack.next(); // Rings is above the original activation.
            SpellAbility original = stack.next().getSpellAbility();
            if (original.getApi() != ApiType.Untap) throw new AssertionError("Expected the original untap ability");
            game.getAction().moveToGraveyard(rings, null);
            SpellAbility counter = stifle.getFirstSpellAbility();
            counter.getTargets().add(original);
            play(game, opponent, counter);
            resolve(game);
            trace(game, actor, rock, "original-countered");
            resolve(game);
            resolve(game);
            trace(game, actor, rock, "countered-copy-resolved");
            return;
        }
        resolve(game);
        if (twoRings) {
            resolve(game);
            resolve(game);
            resolve(game);
            trace(game, actor, rock, "two-rings-one-payment");
            return;
        }
        trace(game, actor, rock, "copy");
        resolve(game);
        trace(game, actor, rock, "copy-resolved");
        play(game, actor, mana);
        resolve(game);
        trace(game, actor, rock, "original-resolved");
    }

    private void runRetarget() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        addCard("Rings of Brighthearth", actor);
        addCards("Plains", 2, actor);
        Card wizard = addCard("Prodigal Sorcerer", actor);
        wizard.setSickness(false);
        Card elf = addCard("Llanowar Elves", opponent);
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override public boolean confirmTrigger(WrappedAbility ability) { return true; }
            @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.isCopied() && ability.getApi() == ApiType.DealDamage) {
                        ability.resetTargets();
                        ability.getTargets().add(elf);
                        ability.setMayChooseNewTargets(false);
                    }
                }
                super.orderAndPlaySimultaneousSa(abilities);
            }
        });
        finish(game);
        SpellAbility damage = wizard.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.DealDamage).findFirst().orElseThrow();
        damage.getTargets().add(opponent);
        play(game, actor, damage);
        resolve(game);
        resolve(game);
        resolve(game);
        System.out.printf("TRACE activation-copy|retargeted|%d|%d|%d%n", opponent.getLife(),
                opponent.getCardsIn(ZoneType.Graveyard).size(), game.getStack().size());
    }

    private void runBenchmark() {
        for (int batch = 0; batch < 9; batch++) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().getFirst();
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            Card rock = addCard("Basalt Monolith", actor);
            addCard("Rings of Brighthearth", actor);
            addCards("Plains", 2, actor);
            actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
                @Override public boolean confirmTrigger(WrappedAbility ability) { return true; }
            });
            finish(game);
            SpellAbility mana = rock.getManaAbilities().getFirst();
            SpellAbility untap = rock.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Untap).findFirst().orElseThrow();
            long start = System.nanoTime();
            for (int i = 0; i < 100; i++) {
                play(game, actor, mana);
                play(game, actor, untap);
                resolve(game);
                resolve(game);
                play(game, actor, mana);
                resolve(game);
            }
            long elapsed = System.nanoTime() - start;
            int total = actor.getManaPool().totalMana();
            int colorless = actor.getManaPool().getAmountOfColor((byte) ManaAtom.COLORLESS);
            if (total != 102 || colorless != 102 || rock.isTapped() || !game.getStack().isEmpty()) {
                throw new AssertionError("Expected an untapped Monolith, 102 colorless mana, and an empty stack");
            }
            if (batch >= 2) System.out.printf("BENCH %d%n", elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            ActivationCopyTrace trace = new ActivationCopyTrace();
            trace.initializeModel();
            if (args.length == 1 && args[0].equals("--bench")) {
                trace.runBenchmark();
                return;
            }
            for (String label : List.of("normal", "countered", "twice")) trace.runMonolith(label);
            trace.runRetarget();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Basalt Monolith + Rings of Brighthearth");
            System.out.println("Java passed the original Basalt Monolith + Rings of Brighthearth combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
