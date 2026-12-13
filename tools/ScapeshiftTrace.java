package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class ScapeshiftTrace extends SimulationTest {
    private static final String VALAKUT = "Valakut, the Molten Pinnacle";

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private void run(String label) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card shift = addCardToZone("Scapeshift", actor, ZoneType.Hand);
        addCards("Forest", 7, actor);
        addCardToZone(VALAKUT, actor, ZoneType.Library);
        int mountains = label.equals("five") ? 5 : 6;
        for (int i = 0; i < mountains; ++i) addCardToZone("Mountain", actor, ZoneType.Library);
        addCardToZone("Grizzly Bears", actor, ZoneType.Library);
        addCardToZone("Forest", actor, ZoneType.Library);
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            int picks = 0;

            @Override
            public CardCollectionView choosePermanentsToSacrifice(SpellAbility sa, int min,
                    int max, CardCollectionView available, String message) {
                return label.equals("zero") ? CardCollection.EMPTY : new CardCollection(available);
            }

            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility sa, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                String name = picks++ == 0 ? VALAKUT : "Mountain";
                return cards.stream().filter(card -> card.getName().equals(name)).findFirst().orElse(null);
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card shown, Map<String, Object> params) {
                return !label.equals("decline") || !sa.getHostCard().getName().equals(VALAKUT);
            }
        });
        finish(game);
        SpellAbility spell = shift.getFirstSpellAbility();
        spell.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(spell, actor, game)) throw new AssertionError("Expected to cast Scapeshift");
        game.getStack().resolveStack();
        finish(game);
        long tapped = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
        long yard = actor.getCardsIn(ZoneType.Graveyard).stream().filter(Card::isLand).count();
        System.out.printf("TRACE scapeshift|%s|search|%d|%d|%d%n", label, tapped, yard, game.getStack().size());

        if (label.equals("leave-mountain") || label.equals("leave-source")) {
            String name = label.equals("leave-mountain") ? "Mountain" : VALAKUT;
            Card departing = actor.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
            game.getAction().moveToGraveyard(departing, null);
            finish(game);
        }
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
        System.out.printf("TRACE scapeshift|%s|life|%d%n", label, opponent.getLife());
    }

    public static void main(String[] args) {
        try {
            ScapeshiftTrace trace = new ScapeshiftTrace();
            trace.initializeModel();
            for (String label : List.of("five", "six", "leave-mountain", "leave-source", "decline", "zero")) {
                trace.run(label);
            }
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Scapeshift + Valakut");
            System.out.println("Java passed the original Scapeshift + Valakut combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
