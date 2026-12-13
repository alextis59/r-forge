package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtilCost;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

public final class CounterCostsTrace extends SimulationTest {
    private Game fixture(List<String> first, List<String> second) {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst();
        Player two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        for (String land : first) addCard(land, one);
        for (String land : second) addCard(land, two);
        for (Player player : game.getPlayers()) {
            for (String name : List.of("Island", "Forest", "Mountain")) {
                addCardToZone(name, player, ZoneType.Library);
            }
        }
        finish(game);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty()) resolve(game);
    }

    private SpellAbility inHand(Player player, String name) {
        SpellAbility ability = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        ability.setActivatingPlayer(player);
        return ability;
    }

    private static SpellAbility cast(SpellAbility spell, GameObject target, int x) {
        Player player = spell.getActivatingPlayer();
        if (spell.costHasManaX()) spell.setXManaCostPaid(x);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, ability -> {
            if (ability.costHasManaX()) ability.setXManaCostPaid(x);
            ability.resetTargets();
            if (target != null) ability.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + spell);
        Game game = player.getGame();
        SpellAbility announced = game.getStack().peekAbility();
        finish(game);
        return announced;
    }

    private static long tapped(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isLand() && card.isTapped()).count();
    }

    private Game knotFixture(int spare, int delve, int islands) {
        List<String> lands = new ArrayList<>();
        lands.add("Mountain");
        for (int i = 0; i < spare; i++) lands.add("Island");
        Game game = fixture(lands, Collections.nCopies(islands, "Island"));
        Player two = game.getPlayers().getLast();
        for (int i = 0; i < delve; i++) addCardToZone("Forest", two, ZoneType.Graveyard);
        return game;
    }

    private void knot(String name, int x, int spare, boolean accept) {
        Game game = knotFixture(spare, 3, 2);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        SpellAbility bolt = cast(inHand(one, "Lightning Bolt"), two, 0);
        cast(inHand(two, "Logic Knot"), bolt, x);
        PlayerControllerAi payer = new PlayerControllerAi(game, one, one.getLobbyPlayer()) {
            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility ability, boolean alreadyPaid,
                    FCollectionView<Player> payers) {
                return accept && !alreadyPaid && ComputerUtilCost.canPayCost(cost, ability, one, true)
                        && new CostPayment(cost, ability).payComputerCosts(new AiCostDecision(one, ability, true));
            }
        };
        one.runWithController(() -> drain(game), payer);
        System.out.printf("TRACE counter-costs|knot-%s|%d|%d|%d%n",
                name, tapped(one), two.getLife(), two.getCardsIn(ZoneType.Exile).size());
    }

    private void knotAi(String name, int spare, int delve, int islands) {
        Game game = knotFixture(spare, delve, islands);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        SpellAbility bolt = cast(inHand(one, "Lightning Bolt"), two, 0);
        SpellAbility knot = inHand(two, "Logic Knot");
        boolean plays = ((PlayerControllerAi) two.getController()).getAi().canPlaySa(knot).willingToPlay();
        int x = plays ? knot.getXManaCostPaid() : 0;
        if (plays) cast(knot, bolt, x);
        drain(game);
        String marker = name.equals("delve") ? "DIVERGENCE" : "TRACE";
        System.out.printf("%s counter-costs|knot-ai-%s|%d|%d|%d%n",
                marker, name, x, two.getLife(), two.getCardsIn(ZoneType.Exile).size());
    }

    private void targets(String name, int x, int lands) {
        Game game = fixture(Collections.nCopies(lands, "Island"),
                List.of("Island", "Island", "Island"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        SpellAbility spell = cast(inHand(one, name), name.equals("Gitaxian Probe") ? two : null, x);
        for (String counter : List.of("Mental Misstep", "Minor Misstep", "Spell Snare",
                "Horribly Awry", "Disdainful Stroke")) {
            System.out.printf("TRACE counter-costs|target|%s|%d|%s|%b%n",
                    name, x, counter, inHand(two, counter).canTargetSpellAbility(spell));
        }
    }

    private void misstep() {
        Game game = fixture(List.of("Mountain"), List.of("Island"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        SpellAbility bolt = cast(inHand(one, "Lightning Bolt"), two, 0);
        cast(inHand(two, "Mental Misstep"), bolt, 0);
        drain(game);
        System.out.printf("TRACE counter-costs|misstep-blue|%d|%d%n", two.getLife(), tapped(two));
    }

    private void flusterstorm() {
        Game game = fixture(List.of("Island", "Island", "Island", "Mountain"), List.of("Island"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        SpellAbility sorcery = cast(inHand(one, "Divination"), null, 0);
        SpellAbility instant = cast(inHand(one, "Shock"), two, 0);
        cast(inHand(two, "Flusterstorm"), sorcery, 0);
        PlayerControllerAi copier = new PlayerControllerAi(game, two, two.getLobbyPlayer()) {
            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                int copy = 0;
                for (SpellAbility ability : abilities) {
                    if (ability.isCopied()) {
                        ability.setMayChooseNewTargets(false);
                        ability.resetTargets();
                        ability.getTargets().add(copy++ == 0 ? sorcery : instant);
                    }
                }
                super.orderAndPlaySimultaneousSa(abilities);
            }
        };
        two.runWithController(() -> resolve(game), copier);
        int copies = game.getStack().size() - 3;
        drain(game);
        System.out.printf("TRACE counter-costs|flusterstorm|%d|%d|%d%n",
                copies, two.getLife(), one.getCardsIn(ZoneType.Hand).size());
    }

    public static void main(String[] args) {
        try {
            CounterCostsTrace trace = new CounterCostsTrace();
            trace.initializeModel();
            trace.knot("paid", 2, 2, true);
            trace.knot("declined", 2, 2, false);
            trace.knot("short", 2, 1, true);
            trace.knot("zero", 0, 0, true);
            trace.knotAi("mana", 1, 0, 5);
            trace.knotAi("delve", 1, 4, 2);
            trace.knotAi("short", 2, 2, 2);
            trace.targets("Walking Ballista", 1, 2);
            trace.targets("Walking Ballista", 2, 4);
            trace.targets("Memnite", 0, 0);
            trace.targets("Gitaxian Probe", 0, 1);
            trace.misstep();
            trace.flusterstorm();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
