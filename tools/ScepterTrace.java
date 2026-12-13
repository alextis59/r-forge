package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.GameEntity;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.OptionalCost;
import forge.game.spellability.Spell;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.Map;

public final class ScepterTrace extends SimulationTest {
    private static final String SCEPTER = "Isochron Scepter";
    private static final String CHANT = "Orim's Chant";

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
        Card scepter = addCardToZone(SCEPTER, actor, ZoneType.Hand);
        Card original = addCardToZone(CHANT, actor, ZoneType.Hand);
        Card shock = addCardToZone("Shock", opponent, ZoneType.Hand);
        Card counter = addCardToZone("Counterspell", opponent, ZoneType.Hand);
        Card attacker = addCard("Juggernaut", opponent);
        attacker.setSickness(false);
        addCards("Forest", 2, actor);
        addCards("Mountain", 1, opponent);
        addCards("Island", 2, opponent);

        setChoices(game, actor, opponent, label);
        Card host = imprint(game, actor, scepter);
        addCards("Forest", 2, actor);
        if (label.equals("kick") || label.equals("counter")) addCard("Plains", actor);
        activate(game, actor, host);
        if (label.equals("leave-source")) game.getAction().moveToGraveyard(host, null);
        finish(game);
        game.getStack().resolveStack();
        finish(game);
        long tapped = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isLand() && c.isTapped()).count();
        boolean originalExiled = actor.getCardsIn(ZoneType.Exile).contains(original);
        System.out.printf("TRACE scepter|%s|copy|%d|%b|%d%n",
                label, game.getStack().size(), originalExiled, tapped);
        if (label.equals("counter")) {
            SpellAbility reply = counter.getFirstSpellAbility();
            reply.setActivatingPlayer(opponent);
            SpellAbility copy = game.getStack().peekAbility();
            if (!((PlayerControllerAi) opponent.getController()).playWithRollback(reply,
                    sa -> sa.getTargets().add(copy))) throw new AssertionError("counter the copy");
        }
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
        Spell proposed = (Spell) shock.getFirstSpellAbility();
        proposed.setActivatingPlayer(opponent);
        game.getPhaseHandler().setPriority(opponent);
        Card candidate = proposed.canPlayFromHost();
        boolean canCast = candidate != null && proposed.checkRestrictions(candidate, opponent);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, opponent);
        boolean canAttack = CombatUtil.canAttack(attacker, actor);
        System.out.printf("TRACE scepter|%s|permissions|%b|%b%n", label, canCast, canAttack);
    }

    private static void setChoices(Game game, Player actor, Player opponent, String label) {
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility trigger) {
                return !label.equals("no-imprint");
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card shown, Map<String, Object> params) {
                return !label.equals("decline") || sa.getApi() != ApiType.Play;
            }

            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility sa, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                return cards.isEmpty() ? null : cards.getFirst();
            }

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility sa, String title, boolean optional,
                    Player targetedPlayer, Map<String, Object> params) {
                return options.isEmpty() ? null : options.getFirst();
            }

            @Override
            public boolean playSaFromPlayEffect(SpellAbility sa) {
                if (label.equals("decline")) return false;
                sa.setActivatingPlayer(actor);
                if (label.equals("kick") || label.equals("counter")) {
                    var costs = GameActionUtil.getOptionalCostValues(sa).stream()
                            .filter(c -> c.getType() == OptionalCost.Kicker1).toList();
                    if (costs.isEmpty()) throw new AssertionError("copy has no kicker option");
                    sa = GameActionUtil.addOptionalCosts(sa, costs);
                }
                return playWithRollback(sa, sa.usesTargeting() ? spell -> spell.getTargets().add(opponent) : null);
            }
        });
    }

    private static Card imprint(Game game, Player actor, Card scepter) {
        SpellAbility artifact = scepter.getFirstSpellAbility();
        artifact.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(artifact, actor, game)) throw new AssertionError("cast Scepter");
        game.getStack().resolveStack();
        finish(game);
        game.getStack().resolveStack();
        finish(game);
        return actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(SCEPTER)).findFirst().orElseThrow();
    }

    private static void activate(Game game, Player actor, Card host) {
        SpellAbility activation = host.getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.Play).findFirst().orElseThrow();
        activation.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(activation, actor, game)) throw new AssertionError("activate Scepter");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().getFirst();
            Player opponent = game.getPlayers().getLast();
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            Card scepter = addCardToZone(SCEPTER, actor, ZoneType.Hand);
            Card reversal = addCardToZone("Dramatic Reversal", actor, ZoneType.Hand);
            addCards("Forest", 2, actor);
            addCard("Juggernaut", opponent).setSickness(false);
            addCards("Mountain", 1, opponent);
            addCards("Island", 2, opponent);
            addCardToZone("Shock", opponent, ZoneType.Hand);
            addCardToZone("Counterspell", opponent, ZoneType.Hand);
            for (int i = 0; i < 4; ++i) addCardToZone("Forest", opponent, ZoneType.Library);
            setChoices(game, actor, opponent, "reversal");
            Card host = imprint(game, actor, scepter);
            Card ring = addCard("Sol Ring", actor);
            finish(game);
            long start = System.nanoTime();
            for (int cycle = 0; cycle < 100; ++cycle) {
                activate(game, actor, host);
                game.getStack().resolveStack();
                finish(game);
                if (game.getStack().isEmpty()) throw new AssertionError("expected copied Dramatic Reversal");
                game.getStack().resolveStack();
                finish(game);
            }
            long elapsed = System.nanoTime() - start;
            if (host.isTapped() || ring.isTapped() || !actor.getCardsIn(ZoneType.Exile).contains(reversal)
                    || actor.getCardsIn(ZoneType.Exile).size() != 1 || !game.getStack().isEmpty()) {
                throw new AssertionError("unexpected Scepter and Reversal end state");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            ScepterTrace trace = new ScepterTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            for (String label : List.of("free", "kick", "decline", "leave-source", "counter", "no-imprint")) {
                trace.run(label);
            }
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Isochron Scepter + Orim's Chant");
            System.out.println("Java passed the original Isochron Scepter + Orim's Chant combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
