package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.LobbyPlayerAi;
import forge.ai.PlayerControllerAi;
import forge.deck.Deck;
import forge.game.Game;
import forge.game.GameRules;
import forge.game.GameStage;
import forge.game.GameType;
import forge.game.Match;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerController;
import forge.game.player.RegisteredPlayer;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

public final class OppositionAgentTrace extends SimulationTest {
    private static final String AGENT = "Opposition Agent";
    private static final String MARALEN = "Maralen of the Mornsong";

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static PlayerControllerAi selector(Player player, Player sponsor, AtomicBoolean controlled) {
        return new PlayerControllerAi(player.getGame(), player, sponsor.getLobbyPlayer()) {
            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility sa, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (origin.contains(ZoneType.Library)) {
                    if (player.getControllingPlayer() == sponsor) controlled.set(true);
                    return cards.stream().filter(c -> c.getName().equals("Doom Blade"))
                            .findFirst().orElse(cards.isEmpty() ? null : cards.getFirst());
                }
                return super.chooseSingleCardForZoneChange(destination, origin, sa, cards, reveal, prompt,
                        optional, decider);
            }
        };
    }

    private Game controlledSearchFixture(AtomicBoolean controlled) {
        var lobby = new LobbyPlayerAi("agent", null) {
            @Override
            public PlayerController createMindSlaveController(Player master, Player slave) {
                return selector(slave, master, controlled);
            }
        };
        var registered = List.of(
                new RegisteredPlayer(new Deck()).setPlayer(lobby),
                new RegisteredPlayer(new Deck()).setPlayer(new LobbyPlayerAi("searcher", null)));
        var rules = new GameRules(GameType.Constructed);
        var game = new Game(registered, rules, new Match(rules, registered, "Search Test"));
        game.setAge(GameStage.Play);
        Player victim = game.getPlayers().getLast();
        victim.dangerouslySetController(selector(victim, victim, controlled));
        return game;
    }

    private void run(String label) {
        var controlled = new AtomicBoolean(false);
        Game game = controlledSearchFixture(controlled);
        Player actor = game.getPlayers().getFirst();
        Player victim = game.getPlayers().getLast();
        addCards("Plains", 2, actor);
        addCard(MARALEN, actor);
        Card agent = label.equals("maralen") ? null : addCard(AGENT, actor);
        Card bears = addCard("Grizzly Bears", victim);
        addCardToZone("Forest", victim, ZoneType.Library);
        Card blade = addCardToZone("Doom Blade", victim, ZoneType.Library);
        addCardToZone("Island", victim, ZoneType.Library);
        if (label.equals("loss")) victim.setLife(3, null);
        game.getPhaseHandler().devModeSet(PhaseType.DRAW, victim, 2);
        finish(game);
        victim.drawCards(1);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(victim), false);
        finish(game);
        System.out.printf("TRACE opposition|%s|draw|%d|%d%n",
                label, victim.getCardsIn(ZoneType.Hand).size(), game.getStack().size());

        if (label.equals("agent-left")) {
            game.getAction().moveToGraveyard(agent, null);
            finish(game);
        }
        game.getStack().resolveStack();
        finish(game);
        System.out.printf("TRACE opposition|%s|controller|%b%n", label, controlled.get());
        boolean inHand = victim.getCardsIn(ZoneType.Hand).contains(blade);
        boolean inExile = victim.getCardsIn(ZoneType.Exile).stream()
                .anyMatch(card -> card.equals(blade) && !card.isFaceDown());
        System.out.printf("TRACE opposition|%s|search|%d|%b|%b|%d%n", label, victim.getLife(),
                inHand, inExile, victim.getCardsIn(ZoneType.Library).size());

        if (label.equals("agent")) {
            game.getAction().moveToGraveyard(agent, null);
            finish(game);
            Card offered = victim.getCardsIn(ZoneType.Exile).stream()
                    .filter(card -> card.equals(blade)).findFirst().orElseThrow();
            game.getPhaseHandler().setPriority(actor);
            SpellAbility cast = offered.getAllPossibleAbilities(actor, true).stream()
                    .filter(SpellAbility::isSpell).findFirst().orElseThrow();
            cast.setActivatingPlayer(actor);
            if (!((PlayerControllerAi) actor.getController()).playWithRollback(cast,
                    spell -> spell.getTargets().add(bears))) throw new AssertionError("cast the exiled Doom Blade");
            finish(game);
            game.getStack().resolveStack();
            finish(game);
            System.out.printf("TRACE opposition|%s|cast|%b|%b%n", label,
                    victim.getCardsIn(ZoneType.Graveyard).contains(bears),
                    victim.getCardsIn(ZoneType.Graveyard).contains(blade));
        }
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            var controlled = new AtomicBoolean(false);
            Game game = controlledSearchFixture(controlled);
            Player actor = game.getPlayers().getFirst();
            Player victim = game.getPlayers().getLast();
            addCards("Plains", 2, actor);
            addCard(MARALEN, actor);
            addCard(AGENT, actor);
            addCard("Grizzly Bears", victim);
            for (String name : List.of("Forest", "Doom Blade", "Island")) addCardToZone(name, victim, ZoneType.Library);
            for (int i = 0; i < 103; ++i) addCardToZone("Forest", victim, ZoneType.Library);
            victim.setLife(1000, null);
            game.getPhaseHandler().devModeSet(PhaseType.DRAW, victim, 2);
            finish(game);
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                victim.drawCards(1);
                game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(victim), false);
                finish(game);
                game.getStack().resolveStack();
                finish(game);
            }
            long elapsed = System.nanoTime() - start;
            if (!game.getStack().isEmpty() || victim.getLife() != 700
                    || !victim.getCardsIn(ZoneType.Hand).isEmpty()
                    || victim.getCardsIn(ZoneType.Exile).size() != 100
                    || victim.getCardsIn(ZoneType.Library).size() != 6 || !controlled.get()) {
                throw new AssertionError("unexpected Maralen and Opposition Agent end state");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            OppositionAgentTrace trace = new OppositionAgentTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            for (String label : List.of("maralen", "agent", "agent-left", "loss")) trace.run(label);
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Maralen of the Mornsong + Opposition Agent");
            System.out.println("Java passed the original Maralen of the Mornsong + Opposition Agent combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
