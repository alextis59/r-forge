package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayDeque;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

public final class FlashHulkTrace extends SimulationTest {
    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static boolean contains(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().anyMatch(card -> card.getName().equals(name));
    }

    private void run(String label) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card flash = addCardToZone("Flash", actor, ZoneType.Hand);
        addCardToZone("Protean Hulk", actor, ZoneType.Hand);
        addCards("Island", 1, actor);
        addCards("Forest", label.equals("pay") ? 6 : 1, actor);
        if (label.equals("cage")) addCard("Grafdigger's Cage", game.getPlayers().getLast());
        for (String name : List.of("Grizzly Bears", "Hill Giant", "Ornithopter", "Colossal Dreadmaw", "Forest")) {
            addCardToZone(name, actor, ZoneType.Library);
        }
        int librarySize = actor.getCardsIn(ZoneType.Library).size();
        var picks = new ArrayDeque<>(label.equals("empty") ? List.<String>of()
                : List.of("Grizzly Bears", "Hill Giant", "Colossal Dreadmaw", "Ornithopter"));
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility sa, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (origin.contains(ZoneType.Hand)) {
                    return label.equals("decline") ? null : cards.stream()
                            .filter(card -> card.getName().equals("Protean Hulk")).findFirst().orElse(null);
                }
                while (!picks.isEmpty()) {
                    String name = picks.remove();
                    Card chosen = cards.stream().filter(card -> card.getName().equals(name)).findFirst().orElse(null);
                    if (chosen != null) return chosen;
                    if (name.equals("Colossal Dreadmaw") && !label.equals("cage")) {
                        System.out.println("TRACE flash-hulk|budget-filters-large-creature");
                    }
                }
                return null;
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card shown, Map<String, Object> params) {
                return true;
            }

            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility sa, boolean alreadyPaid,
                    FCollectionView<Player> payers) {
                if (!label.equals("pay")) return false;
                if (!new CostPayment(cost, sa).payComputerCosts(new AiCostDecision(actor, sa, true))) {
                    throw new AssertionError("Expected enough mana to keep Protean Hulk");
                }
                return true;
            }
        });
        finish(game);
        SpellAbility spell = flash.getFirstSpellAbility();
        spell.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(spell, actor, game)) throw new AssertionError("Expected to cast Flash");
        game.getStack().resolveStack();
        finish(game);
        long tapped = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
        System.out.printf("TRACE flash-hulk|flash-%s|%b|%b|%b|%d|%d%n", label,
                contains(actor, ZoneType.Hand, "Protean Hulk"), contains(actor, ZoneType.Battlefield, "Protean Hulk"),
                contains(actor, ZoneType.Graveyard, "Protean Hulk"), game.getStack().size(), tapped);
        if (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
            String creatures = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature)
                    .map(Card::getName).sorted().collect(Collectors.joining(","));
            System.out.printf("TRACE flash-hulk|search-%s|%s|%d|%d%n", label, creatures,
                    librarySize - actor.getCardsIn(ZoneType.Library).size(), game.getStack().size());
        }
    }

    public static void main(String[] args) {
        try {
            FlashHulkTrace trace = new FlashHulkTrace();
            trace.initializeModel();
            for (String label : List.of("decline", "pay", "sacrifice", "empty", "cage")) trace.run(label);
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Flash + Protean Hulk");
            System.out.println("Java passed the original Flash + Protean Hulk combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
