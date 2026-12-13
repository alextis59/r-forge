package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;

/** Match each storage land's entry, counter placement and mana activation. */
public final class StorageManaTrace extends SimulationTest {
    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static String pool(Player player, boolean restricted) {
        int[] counts = new int[6];
        for (var unit : player.getManaPool()) {
            if (unit.isRestricted() == restricted) {
                counts[Integer.numberOfTrailingZeros(Byte.toUnsignedInt(unit.getColor()))]++;
            }
        }
        return String.format("%d/%d/%d/%d/%d/%d",
                counts[0], counts[1], counts[2], counts[3], counts[4], counts[5]);
    }

    private static void trace(Game game, Player player, Card land, String step) {
        System.out.printf("TRACE storage-mana|%s|%s|%b|%d|%s|%s|%d%n",
                land.getName(), step, land.isTapped(), land.getCounters(CounterEnumType.STORAGE),
                pool(player, false), pool(player, true), game.getStack().size());
    }

    private void run(String mode, String name, String colors) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1);
        Card first = addCard("Island", player);
        Card second = addCard("Island", player);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        finish(game);
        Card land = player.playLand(addCardToZone(name, player, ZoneType.Hand), null);
        finish(game);
        trace(game, player, land, "entry");

        if (mode.equals("upkeep")) {
            for (Player p : game.getPlayers()) {
                for (int i = 0; i < 10; i++) {
                    addCardToZone("Island", p, ZoneType.Library);
                }
            }
            for (int turn = 0; turn < 4; turn++) {
                if (!game.getPhaseHandler().devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))) {
                    throw new AssertionError("Could not reach an upkeep for " + name);
                }
                resolve(game);
            }
        } else {
            var deposit = land.getSpellAbilities().stream()
                    .filter(a -> a.getApi() == ApiType.PutCounter).findFirst().orElseThrow();
            deposit.setActivatingPlayer(player);
            for (int turn = 0; turn < 2; turn++) {
                first.setTapped(false);
                second.setTapped(false);
                land.setTapped(false);
                if (!((PlayerControllerAi) player.getController()).playWithRollback(deposit, null)) {
                    throw new AssertionError("Could not deposit on " + name);
                }
                resolve(game);
            }
        }
        trace(game, player, land, "stored");
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        if (!mode.equals("mixed")) {
            first.setTapped(false);
            second.setTapped(false);
            land.setTapped(false);
        }
        var withdrawal = land.getManaAbilities().stream()
                .filter(a -> "X".equals(a.getParam("Amount"))).findFirst().orElseThrow();
        withdrawal.setActivatingPlayer(player);
        withdrawal.setXManaCostPaid(2);
        if (colors.length() == 2) {
            withdrawal.getManaPart().setExpressChoice(colors.substring(0, 1) + " " + colors.substring(1));
        }
        if (!ComputerUtil.playNoStack(player, withdrawal, game, false)) {
            throw new AssertionError("Could not withdraw from " + name);
        }
        finish(game);
        trace(game, player, land, "withdrawn");
    }

    public static void main(String[] args) {
        try {
            var trace = new StorageManaTrace();
            trace.initializeModel();
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                String[] row = line.split("\t");
                trace.run(row[0], row[1], row[2]);
            }
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
