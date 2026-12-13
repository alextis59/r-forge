package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class KarnArtifactsTrace extends SimulationTest {
    private static final String KARN = "Karn, the Great Creator";
    private static final String LATTICE = "Mycosynth Lattice";

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static boolean canActivate(Card card, boolean mana) {
        SpellAbility ability = card.getSpellAbilities().stream()
                .filter(sa -> mana ? sa.isManaAbility() : sa.getApi() == ApiType.Draw)
                .findFirst().orElseThrow();
        Player controller = card.getController();
        controller.getGame().getPhaseHandler().setPriority(controller);
        ability.setActivatingPlayer(controller);
        return ability.canPlay() && ability.checkRestrictions(controller);
    }

    private static void lockState(String label, Card forest, Card enemyForest, Card top) {
        System.out.printf("TRACE karn-artifacts|lock|%s|%b|%b|%b%n", label,
                canActivate(forest, true), canActivate(enemyForest, true), canActivate(top, false));
    }

    private Card addKarn(Player player) {
        Card karn = addCard(KARN, player);
        karn.setCounters(CounterEnumType.LOYALTY, 5);
        return karn;
    }

    private void lock() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, enemy);
        Card karn = addKarn(actor);
        Card forest = addCard("Forest", actor);
        Card enemyForest = addCard("Forest", enemy);
        Card top = addCard("Sensei's Divining Top", enemy);
        finish(game);
        lockState("karn", forest, enemyForest, top);
        Card lattice = addCard(LATTICE, actor);
        finish(game);
        lockState("both", forest, enemyForest, top);
        game.getAction().moveToGraveyard(lattice, null);
        finish(game);
        lockState("lattice-left", forest, enemyForest, top);
        addCard(LATTICE, actor);
        game.getAction().moveToGraveyard(karn, null);
        finish(game);
        lockState("karn-left", forest, enemyForest, top);
    }

    private static void play(Player actor, Card karn, ApiType api, Card target) {
        SpellAbility ability = karn.getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == api).findFirst().orElseThrow();
        actor.getGame().getPhaseHandler().setPriority(actor);
        ability.setActivatingPlayer(actor);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(ability, sa -> {
            if (target != null) sa.getTargets().add(target);
        })) throw new AssertionError("can't activate " + api);
    }

    private static void animatedState(String label, Card lattice) {
        boolean creature = lattice.isCreature();
        System.out.printf("TRACE karn-artifacts|animate|%s|%b|%d|%d%n",
                label, creature, creature ? lattice.getNetPower() : 0,
                creature ? lattice.getNetToughness() : 0);
    }

    private void animation() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card karn = addKarn(actor);
        Card lattice = addCard(LATTICE, actor);
        finish(game);
        play(actor, karn, ApiType.Animate, lattice);
        game.getStack().resolveStack();
        finish(game);
        animatedState("resolved", lattice);
        game.getPhaseHandler().devModeSet(PhaseType.UNTAP, enemy, 2);
        game.getCleanup().executeUntil();
        game.getCleanup().executeUntil(enemy);
        finish(game);
        animatedState("opponent-turn", lattice);
        game.getPhaseHandler().devModeSet(PhaseType.UNTAP, actor, 3);
        game.getCleanup().executeUntil();
        game.getCleanup().executeUntil(actor);
        finish(game);
        animatedState("next-turn", lattice);
    }

    private void recover(String label) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card karn = addKarn(actor);
        Card lattice = addCardToZone(LATTICE, actor, ZoneType.Sideboard);
        addCardToZone("Forest", actor, ZoneType.Sideboard);
        Card memnite = addCardToZone("Memnite", actor, ZoneType.Exile);
        addCardToZone("Sol Ring", actor, ZoneType.Exile).turnFaceDown(true);
        addCardToZone("Memnite", enemy, ZoneType.Exile);
        Card choice = switch (label) {
            case "sideboard" -> lattice;
            case "declined" -> null;
            default -> memnite;
        };
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility sa, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (!optional || cards.size() != 2 || !cards.containsAll(List.of(lattice, memnite))) {
                    throw new AssertionError("unexpected recovery choices: " + cards);
                }
                return choice;
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode,
                    String message, List<String> options, Card shown, Map<String, Object> params) {
                if (mode == PlayerActionConfirmMode.ChangeZoneGeneral) return true;
                return super.confirmAction(sa, mode, message, options, shown, params);
            }
        });
        finish(game);
        play(actor, karn, ApiType.ChangeZone, null);
        if (label.equals("source-left")) {
            game.getAction().moveToGraveyard(karn, null);
            finish(game);
        }
        game.getStack().resolveStack();
        finish(game);
        String name = actor.getCardsIn(ZoneType.Hand).stream().findFirst()
                .map(Card::getName).orElse("none");
        System.out.printf("TRACE karn-artifacts|recover|%s|%s|%d|%d%n", label, name,
                actor.getCardsIn(ZoneType.Sideboard).size(), actor.getCardsIn(ZoneType.Exile).size());
    }

    public static void main(String[] args) {
        try {
            var trace = new KarnArtifactsTrace();
            trace.initializeModel();
            trace.lock();
            trace.animation();
            for (String label : List.of("sideboard", "exile", "declined", "source-left")) {
                trace.recover(label);
            }
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    KARN + " + " + LATTICE);
            System.out.println("Java passed the original Karn and Mycosynth Lattice combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
