package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.cost.CostPayment;
import forge.game.cost.CostSacrifice;
import forge.game.cost.CostTapType;
import forge.game.cost.PaymentDecision;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class UrzaThopterTrace extends SimulationTest {
    private static final String URZA = "Urza, Lord High Artificer";
    private static final String FOUNDRY = "Thopter Foundry";
    private static final String SWORD = "Sword of the Meek";

    private static final class ChoiceController extends PlayerControllerAi {
        boolean returnSword = true;

        ChoiceController(Game game, Player player) {
            super(game, player, player.getLobbyPlayer());
        }

        @Override
        public boolean confirmTrigger(WrappedAbility ability) {
            if (ability.getHostCard().getName().equals(SWORD)) return returnSword;
            return super.confirmTrigger(ability);
        }
    }

    private record Board(Game game, Player actor, Card urza, Card foundry, ChoiceController choices) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Some triggers produce others as they are announced.
        }
    }

    private Board fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        ChoiceController choices = new ChoiceController(game, actor);
        actor.dangerouslySetController(choices);
        actor.setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card urza = addCard(URZA, actor);
        Card foundry = addCard(FOUNDRY, actor);
        addCard(SWORD, actor);
        finish(game);
        return new Board(game, actor, urza, foundry, choices);
    }

    private static Card find(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().filter(c -> c.getName().equals(name))
                .findFirst().orElse(null);
    }

    private static List<Card> thopters(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Thopter")).toList();
    }

    private static void activate(Board board, SpellAbility ability, Card artifact) {
        Player actor = board.actor();
        Game game = board.game();
        game.getPhaseHandler().setPriority(actor);
        ability.setActivatingPlayer(actor);
        if (artifact == null || !artifact.isInZone(ZoneType.Battlefield) || !artifact.isArtifact()
                || artifact.getController() != actor || !ability.canPlay() || !ability.checkRestrictions(actor)) {
            throw new AssertionError("illegal choice for " + ability);
        }
        var decision = new AiCostDecision(actor, ability, false) {
            @Override
            public PaymentDecision visit(CostTapType cost) {
                if (artifact.isTapped()) throw new AssertionError("artifact is tapped");
                return PaymentDecision.card(artifact);
            }
            @Override
            public PaymentDecision visit(CostSacrifice cost) {
                if (artifact.isToken()) throw new AssertionError("cannot sacrifice a token");
                return PaymentDecision.card(artifact);
            }
        };
        game.getStack().freezeStack(ability);
        if (!new CostPayment(ability.getPayCosts(), ability).payComputerCosts(decision)) {
            throw new AssertionError("cannot pay for " + ability);
        }
        game.getStack().addAndUnfreeze(ability);
        finish(game);
    }

    private static void tap(Board board, Card artifact) {
        activate(board, board.urza().getManaAbilities().getFirst(), artifact);
    }

    private static void sacrifice(Board board, Card artifact) {
        SpellAbility ability = board.foundry().getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.Token).findFirst().orElseThrow();
        activate(board, ability, artifact);
    }

    private static void resolve(Board board) {
        board.game().getStack().resolveStack();
        finish(board.game());
    }

    private static void trace(Board board, String label) {
        Player actor = board.actor();
        Card sword = find(actor, ZoneType.Battlefield, SWORD);
        List<Card> thopters = thopters(actor);
        Card latest = thopters.isEmpty() ? null : thopters.getLast();
        System.out.printf("TRACE urza-thopter|%s|%d|%d|%b|%b|%b|%b|%d|%d|%d%n",
                label, actor.getLife(), actor.getManaPool().totalMana(),
                find(actor, ZoneType.Graveyard, SWORD) != null, sword != null,
                sword != null && sword.isTapped(), sword != null && thopters.contains(sword.getEquipping()),
                thopters.size(), latest == null ? 0 : latest.getNetPower(), latest == null ? 0 : latest.getNetToughness());
    }

    private void run() {
        Board board = fixture();
        trace(board, "initial");
        Card sword = find(board.actor(), ZoneType.Battlefield, SWORD);
        tap(board, sword);
        trace(board, "tap");
        sacrifice(board, sword);
        trace(board, "sacrifice");
        resolve(board);
        trace(board, "token");
        resolve(board);
        trace(board, "return");

        sword = find(board.actor(), ZoneType.Battlefield, SWORD);
        tap(board, sword);
        sacrifice(board, sword);
        resolve(board);
        board.choices().returnSword = false;
        resolve(board);
        trace(board, "decline");
    }

    private Board exileTop(String card) {
        Board board = fixture();
        Player actor = board.actor();
        addCards("Island", 5, actor);
        addCardToZone(card, actor, ZoneType.Library);
        SpellAbility ability = board.urza().getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.Shuffle).findFirst().orElseThrow();
        play(board, ability, null);
        resolve(board);
        if (find(actor, ZoneType.Exile, card) == null) {
            throw new AssertionError("Urza did not exile " + card);
        }
        return board;
    }

    private static void play(Board board, SpellAbility ability, Player target) {
        board.game().getPhaseHandler().setPriority(board.actor());
        ability.setActivatingPlayer(board.actor());
        if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(ability, sa -> {
            if (target != null) sa.getTargets().add(target);
        })) throw new AssertionError("cannot play " + ability);
        finish(board.game());
    }

    private static void tracePermission(Board board, String label) {
        Player actor = board.actor();
        var exile = actor.getCardsIn(ZoneType.Exile);
        long spells = exile.stream().filter(c -> !c.isLand() && !c.mayPlay(actor).isEmpty()).count();
        long lands = exile.stream().filter(c -> c.isLand() && !c.mayPlay(actor).isEmpty()).count();
        System.out.printf("TRACE urza-thopter|%s|%d|%d|%d|%d%n",
                label, exile.size(), spells, lands, board.game().getPlayers().getLast().getLife());
    }

    private void runPermissions() {
        Board spell = exileTop("Lightning Bolt");
        tracePermission(spell, "free-spell");
        var bolt = find(spell.actor(), ZoneType.Exile, "Lightning Bolt");
        SpellAbility grant = bolt.getAllPossibleAbilities(spell.actor(), false).stream()
                .filter(sa -> sa.isSpell() && sa.getMayPlay() != null).findFirst().orElseThrow();
        if (!grant.getPayCosts().getTotalMana().isZero()) throw new AssertionError("Bolt is not free");
        play(spell, grant, spell.game().getPlayers().getLast());
        resolve(spell);
        tracePermission(spell, "bolt-resolved");

        Board land = exileTop("Plains");
        tracePermission(land, "exiled-land");
        Card plains = find(land.actor(), ZoneType.Exile, "Plains");
        SpellAbility landPlay = plains.getAllPossibleAbilities(land.actor(), false).stream()
                .filter(sa -> sa.isLandAbility() && sa.getMayPlay() != null).findFirst().orElseThrow();
        landPlay.setActivatingPlayer(land.actor());
        if (!landPlay.canPlay()) throw new AssertionError("cannot play the exiled land");
        landPlay.resolve();
        finish(land.game());
        tracePermission(land, "land-played");

        Board expired = exileTop("Divination");
        expired.game().getEndOfTurn().executeUntil();
        expired.game().getCleanup().executeUntil();
        expired.game().getPhaseHandler().devModeSet(PhaseType.UNTAP, expired.game().getPlayers().getLast(), 2);
        finish(expired.game());
        tracePermission(expired, "expired");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture();
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                Card sword = find(board.actor(), ZoneType.Battlefield, SWORD);
                tap(board, sword);
                sacrifice(board, sword);
                resolve(board);
                resolve(board);
            }
            long elapsed = System.nanoTime() - start;
            Card sword = find(board.actor(), ZoneType.Battlefield, SWORD);
            List<Card> thopters = thopters(board.actor());
            if (board.actor().getLife() != 120 || board.actor().getManaPool().totalMana() != 0
                    || thopters.size() != 100 || sword == null || sword.isTapped()
                    || !thopters.getLast().equals(sword.getEquipping()) || !board.game().getStack().isEmpty()) {
                throw new AssertionError("unexpected final state after 100 Thopter Foundry activations");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new UrzaThopterTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            trace.runPermissions();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    URZA + " + " + FOUNDRY + " + " + SWORD);
            System.out.println("Java passed the original Urza, Thopter Foundry and Sword of the Meek combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
