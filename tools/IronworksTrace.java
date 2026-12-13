package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.mana.ManaCost;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.cost.CostPartMana;
import forge.game.cost.CostPayment;
import forge.game.cost.CostSacrifice;
import forge.game.cost.PaymentDecision;
import forge.game.mana.ManaConversionMatrix;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;

public final class IronworksTrace extends SimulationTest {
    private static final String IRONWORKS = "Krark-Clan Ironworks";
    private static final String TRAWLER = "Scrap Trawler";
    private static final String RETRIEVER = "Myr Retriever";
    private static final String FREE = "Memnite";
    private static final String SPELL = "Sol Ring";

    private record Board(Game game, Player actor) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void resolve(Game game) {
        finish(game);
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static Card find(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().filter(c -> c.getName().equals(name))
                .findFirst().orElseThrow(() -> new AssertionError("missing " + name + " in " + zone));
    }

    private static int count(Player player, ZoneType zone, String name) {
        return (int) player.getCardsIn(zone).stream().filter(c -> c.getName().equals(name)).count();
    }

    private static void sacrifice(Board board, Card victim) {
        Player actor = board.actor();
        Game game = board.game();
        SpellAbility ability = find(actor, ZoneType.Battlefield, IRONWORKS)
                .getManaAbilities().getFirst();
        ability.setActivatingPlayer(actor);
        if (!ability.isManaAbility() || !ability.canPlay() || !ability.checkRestrictions(actor)) {
            throw new AssertionError("Ironworks mana ability unavailable");
        }
        game.getStack().freezeStack(ability);
        var decision = new AiCostDecision(actor, ability, false) {
            @Override
            public PaymentDecision visit(CostSacrifice cost) {
                if (!victim.isInZone(ZoneType.Battlefield)
                        || victim.getController() != actor || !victim.isArtifact()) {
                    throw new AssertionError("illegal artifact sacrifice");
                }
                return PaymentDecision.card(victim);
            }
        };
        if (!new CostPayment(ability.getPayCosts(), ability).payComputerCosts(decision)) {
            throw new AssertionError("cannot sacrifice " + victim);
        }
        game.getStack().addAndUnfreeze(ability);
    }

    private Board fixture(List<String> permanents, int spells, boolean bundleSacrifices) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        actor.setTeam(0);
        opponent.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Board board = new Board(game, actor);
        for (String name : permanents) addCard(name, actor);
        for (int i = 0; i < spells; ++i) addCardToZone(SPELL, actor, ZoneType.Hand);
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public boolean payManaCost(ManaCost toPay, CostPartMana costPartMana, SpellAbility sa,
                    String prompt, ManaConversionMatrix matrix, boolean effect) {
                if (bundleSacrifices && sa.isSpell() && sa.getHostCard().getName().equals(SPELL)) {
                    if (!game.getStack().isFrozen() || !sa.getHostCard().isInZone(ZoneType.Stack)) {
                        throw new AssertionError("expected an announced spell during payment");
                    }
                    int height = game.getStack().size();
                    for (String name : List.of(FREE, RETRIEVER, TRAWLER)) {
                        sacrifice(board, find(actor, ZoneType.Battlefield, name));
                        if (game.getStack().size() != height) {
                            throw new AssertionError("death triggers appeared before payment");
                        }
                    }
                }
                return super.payManaCost(toPay, costPartMana, sa, prompt, matrix, effect);
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                var other = new ArrayList<SpellAbility>();
                for (SpellAbility ability : abilities) {
                    String source = ability.getHostCard().getName();
                    if (ability.getApi() != ApiType.ChangeZone
                            || !List.of(TRAWLER, RETRIEVER).contains(source)) {
                        other.add(ability);
                        continue;
                    }
                    var target = actor.getCardsIn(ZoneType.Graveyard).stream()
                            .filter(ability::canTarget).max(Comparator.comparingInt(Card::getCMC));
                    if (target.isPresent()) {
                        ability.resetTargets();
                        ability.getTargets().add(target.orElseThrow());
                        if (!ComputerUtil.playStack(ability, actor, game)) {
                            throw new AssertionError("cannot place a legal artifact recovery");
                        }
                    }
                }
                super.orderAndPlaySimultaneousSa(other);
            }
        });
        finish(game);
        return board;
    }

    private static void cast(Board board, String name) {
        board.game().getPhaseHandler().setPriority(board.actor());
        SpellAbility spell = find(board.actor(), ZoneType.Hand, name).getFirstSpellAbility();
        spell.setActivatingPlayer(board.actor());
        if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(spell, null)) {
            throw new AssertionError("cannot cast " + name);
        }
        finish(board.game());
    }

    private static void rebuild(Board board) {
        for (String name : List.of(TRAWLER, RETRIEVER, FREE)) {
            cast(board, name);
            resolve(board.game());
        }
    }

    private static void trace(Board board, String label) {
        Player player = board.actor();
        System.out.printf("TRACE ironworks|%s|%d|%d|%b|%b|%b|%b|%d|%d|%d|%d%n",
                label, player.getManaPool().totalMana(), board.game().getStack().size(),
                count(player, ZoneType.Battlefield, IRONWORKS) > 0,
                count(player, ZoneType.Battlefield, TRAWLER) > 0,
                count(player, ZoneType.Battlefield, RETRIEVER) > 0,
                count(player, ZoneType.Battlefield, FREE) > 0,
                count(player, ZoneType.Hand, TRAWLER), count(player, ZoneType.Hand, RETRIEVER),
                count(player, ZoneType.Hand, FREE), player.getCardsIn(ZoneType.Graveyard).size());
    }

    private void run() {
        Board board = fixture(List.of(IRONWORKS, RETRIEVER, FREE, TRAWLER), 1, true);
        cast(board, SPELL);
        trace(board, "spell-paid");
        resolve(board.game());
        trace(board, "recovered");
        rebuild(board);
        trace(board, "rebuilt");

        Board single = fixture(List.of(IRONWORKS, TRAWLER, "Mind Stone"), 0, false);
        addCardToZone(SPELL, single.actor(), ZoneType.Graveyard);
        addCardToZone(RETRIEVER, single.actor(), ZoneType.Graveyard);
        addCardToZone(FREE, single.game().getPlayers().getLast(), ZoneType.Graveyard);
        sacrifice(single, find(single.actor(), ZoneType.Battlefield, "Mind Stone"));
        resolve(single.game());
        if (count(single.actor(), ZoneType.Hand, SPELL) != 1) {
            throw new AssertionError("Trawler did not choose the strictly lower owned artifact");
        }
        trace(single, "strictly-lower");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture(List.of(IRONWORKS, TRAWLER, RETRIEVER, FREE), 100, true);
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                cast(board, SPELL);
                resolve(board.game());
                rebuild(board);
            }
            long elapsed = System.nanoTime() - start;
            Player actor = board.actor();
            if (actor.getCardsIn(ZoneType.Battlefield).size() != 104
                    || !actor.getCardsIn(ZoneType.Hand).isEmpty()
                    || !actor.getCardsIn(ZoneType.Graveyard).isEmpty()
                    || actor.getManaPool().totalMana() != 0 || !board.game().getStack().isEmpty()) {
                throw new AssertionError("unexpected state after 100 Ironworks and Trawler cycles");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new IronworksTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    IRONWORKS + " + " + TRAWLER + " + " + RETRIEVER);
            System.out.println("Java passed the original Ironworks, Scrap Trawler and Myr Retriever combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
