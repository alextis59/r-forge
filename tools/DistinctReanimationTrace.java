package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtilCost;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

public final class DistinctReanimationTrace extends SimulationTest {
    private static final String SPELL = "Agadeem's Awakening";

    private Game setup() {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        player.setTeam(1);
        opponent.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        return game;
    }

    private static void traceSpell(Game game, Player player, String mode, String step) {
        var top = game.getStack().isEmpty() ? null : game.getStack().peekAbility();
        var spell = top != null && top.isSpell() ? top : null;
        System.out.printf("TRACE distinct-reanimation|spell-%s|%s|%d|%d|%d|%d|%s|%s%n",
                mode, step, game.getStack().size(), spell == null ? 0 : spell.getXManaCostPaid(),
                spell == null ? 0 : spell.getTargets().size(), player.getLife(),
                String.join(",", player.getCreaturesInPlay().stream().map(Card::getName).sorted().toList()),
                String.join(",", player.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList()));
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void cast(Player player, SpellAbility spell, Consumer<SpellAbility> choice) {
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, choice)) {
            throw new AssertionError("Could not cast " + spell);
        }
    }

    private void awakening(String mode) {
        Game game = setup();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        addCards("Swamp", 6, player);
        for (int i = 0; i < 4; i++) {
            addCardToZone("Island", opponent, ZoneType.Library);
        }
        List<Card> eligible = new ArrayList<>();
        for (String name : List.of("Memnite", "Soul Warden", "Grizzly Bears", "Benalish Knight")) {
            eligible.add(addCardToZone(name, player, ZoneType.Graveyard));
        }
        for (String name : List.of("Runeclaw Bear", "Hill Giant", "Island")) {
            addCardToZone(name, player, ZoneType.Graveyard);
        }
        addCardToZone("Grizzly Bears", opponent, ZoneType.Graveyard);
        Card card = addCardToZone(SPELL, player, ZoneType.Hand);
        SpellAbility spell = card.getFirstSpellAbility();
        spell.setXManaCostPaid(3);
        List<Card> choices = switch (mode) {
            case "lost" -> List.of(eligible.get(2));
            case "none" -> List.of();
            default -> eligible;
        };
        cast(player, spell, sa -> {
            sa.setXManaCostPaid(3);
            sa.resetTargets();
            choices.forEach(sa.getTargets()::add);
        });
        finish(game);
        traceSpell(game, player, mode, "stack");
        if (mode.equals("partial") || mode.equals("lost")) {
            addCard("Swamp", opponent);
            Card exile = addCardToZone("Cremate", opponent, ZoneType.Hand);
            cast(opponent, exile.getFirstSpellAbility(), sa -> sa.getTargets().add(eligible.get(2)));
            resolve(game);
        }
        resolve(game);
        traceSpell(game, player, mode, "after-return");
        while (!game.getStack().isEmpty()) {
            resolve(game);
        }
        traceSpell(game, player, mode, "settled");
    }

    private void undercrypt(String mode) {
        Game game = setup();
        Player player = game.getPlayers().get(1);
        player.setLife(mode.equals("short") ? 2 : 20, null);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility ability,
                    boolean alreadyPaid, FCollectionView<Player> payers) {
                return !mode.equals("decline") && ComputerUtilCost.canPayCost(cost, ability, player, true)
                        && new CostPayment(cost, ability).payComputerCosts(new AiCostDecision(player, ability, true));
            }
        });
        Card card = addCardToZone(SPELL, player, ZoneType.Hand);
        var land = card.getAllPossibleAbilities(player, false).stream()
                .filter(SpellAbility::isLandAbility).findFirst().orElseThrow();
        land.setActivatingPlayer(player);
        if (!land.canPlay()) {
            throw new AssertionError("Land face cannot be played");
        }
        land.resolve();
        finish(game);
        Card onBoard = game.findById(card.getId());
        System.out.printf("TRACE distinct-reanimation|land-%s|played|%d|%s|%d|%b%n",
                mode, player.getLife(), onBoard.getName(), onBoard.getCMC(), onBoard.isTapped());
        Card front = game.getAction().moveToHand(onBoard, null);
        System.out.printf("TRACE distinct-reanimation|land-%s|returned|%d|%s|%d|%b%n",
                mode, player.getLife(), front.getName(), front.getCMC(), front.isTapped());
    }

    public static void main(String[] args) {
        try {
            var trace = new DistinctReanimationTrace();
            trace.initializeModel();
            for (String mode : List.of("all", "partial", "none", "lost")) {
                trace.awakening(mode);
            }
            for (String mode : List.of("pay", "decline", "short")) {
                trace.undercrypt(mode);
            }
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
