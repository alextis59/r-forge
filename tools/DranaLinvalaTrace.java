package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.MagicColor;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class DranaLinvalaTrace extends SimulationTest {
    private static final String DRANA = "Drana and Linvala";
    private static final String BELL = "Kormus Bell";
    private static final String URBORG = "Urborg, Tomb of Yawgmoth";
    private static final String SHADE = "Frozen Shade";

    private record Board(Game game, Player actor, Player enemy) {}

    private Board fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        return new Board(game, actor, enemy);
    }

    private Board landFixture() {
        Board board = fixture();
        addCard(DRANA, board.actor()).setSickness(false);
        addCard(BELL, board.actor());
        addCard("Island", board.enemy()).setSickness(false);
        addCard("Swamp", board.enemy()).setSickness(false);
        finish(board.game());
        return board;
    }

    private static Card find(Player seat, ZoneType zone, String name) {
        return seat.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Complete announcements before passing priority.
        }
    }

    private static void play(Board board, Player player, SpellAbility ability) {
        board.game().getPhaseHandler().setPriority(player);
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, ignored -> {})) {
            throw new AssertionError("cannot play " + ability);
        }
        finish(board.game());
    }

    private static SpellAbility tapFor(Card land, String color) {
        return land.getManaAbilities().stream()
                .filter(ability -> ability.getManaPart().getOrigProduced().equals(color))
                .findFirst().orElseThrow();
    }

    private static boolean canTapForMana(Card land, Player player) {
        for (SpellAbility ability : land.getManaAbilities()) {
            ability.setActivatingPlayer(player);
            if (ability.canPlay() && ability.checkRestrictions(player)) return true;
        }
        return false;
    }

    private static int manaColors(Card card) {
        int colors = 0;
        for (SpellAbility ability : card.getManaAbilities()) {
            for (String color : ability.getManaPart().getOrigProduced().split(" ")) {
                colors |= MagicColor.fromName(color);
            }
        }
        return colors;
    }

    private static void landTrace(Board board, String step) {
        Card island = find(board.enemy(), ZoneType.Battlefield, "Island");
        Card swamp = find(board.enemy(), ZoneType.Battlefield, "Swamp");
        Card drana = find(board.actor(), ZoneType.Battlefield, DRANA);
        int readyMana = (canTapForMana(island, board.enemy()) ? 1 : 0)
                + (canTapForMana(swamp, board.enemy()) ? 1 : 0);
        System.out.printf("TRACE drana|land|%s|%b|%b|%d|%d|%d|%d|%b|%d%n",
                step, island.getType().hasSubtype("Swamp"), island.isCreature(),
                island.isCreature() ? island.getNetPower() : 0, swamp.isCreature() ? swamp.getNetPower() : 0,
                manaColors(drana), readyMana, drana.isTapped(), board.actor().getManaPool().totalMana());
    }

    private void run() {
        Board board = landFixture();
        landTrace(board, "bell");
        Card urborg = addCard(URBORG, board.actor());
        finish(board.game());
        landTrace(board, "urborg");
        play(board, board.actor(), tapFor(find(board.actor(), ZoneType.Battlefield, DRANA), "U"));
        landTrace(board, "borrowed");
        board.game().getAction().moveToHand(urborg, null);
        finish(board.game());
        landTrace(board, "urborg-left");
        board.game().getAction().moveToGraveyard(find(board.actor(), ZoneType.Battlefield, BELL), null);
        finish(board.game());
        landTrace(board, "bell-left");

        Board pump = fixture();
        Card drana = addCard(DRANA, pump.actor());
        Card plains = addCard("Plains", pump.actor());
        addCard(SHADE, pump.actor());
        Card donor = addCard(SHADE, pump.enemy());
        finish(pump.game());
        SpellAbility ability = drana.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility()
                && sa.getApi() == ApiType.Pump).findFirst().orElseThrow();
        play(pump, pump.actor(), ability);
        pump.game().getStack().resolveStack();
        finish(pump.game());
        System.out.printf("TRACE drana|pump|converted|%d|%d|%b%n",
                drana.getNetPower(), drana.getNetToughness(), plains.isTapped());
        pump.game().getAction().moveToGraveyard(donor, null);
        finish(pump.game());
        System.out.printf("TRACE drana|pump|donor-left|%d|%d|%b%n",
                drana.getNetPower(), drana.getNetToughness(),
                drana.getSpellAbilities().stream().anyMatch(sa -> sa.getApi() == ApiType.Pump));
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = landFixture();
            Card island = find(board.enemy(), ZoneType.Battlefield, "Island");
            Card urborg = addCardToZone(URBORG, board.actor(), ZoneType.Hand);
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                urborg = board.game().getAction().moveToPlay(urborg, board.actor(), null, Map.of());
                finish(board.game());
                if (!island.isCreature() || island.getNetPower() != 1 || canTapForMana(island, board.enemy())) {
                    throw new AssertionError("expected the land lock");
                }
                urborg = board.game().getAction().moveToHand(urborg, null);
                finish(board.game());
                if (island.isCreature() || !canTapForMana(island, board.enemy())) {
                    throw new AssertionError("expected the land lock to lift");
                }
            }
            long elapsed = System.nanoTime() - start;
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new DranaLinvalaTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    DRANA + " + Urborg + " + BELL);
            System.out.println("Java passed the original Drana and Linvala combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
