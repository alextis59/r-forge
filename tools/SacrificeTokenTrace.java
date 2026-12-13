package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;

/** Match sacrifice, mana payment, token resolution and the resulting Pilot abilities. */
public final class SacrificeTokenTrace extends SimulationTest {
    private static void trace(Game game, Player player, Card source, String step, String subtype) {
        var battlefield = player.getCardsIn(ZoneType.Battlefield);
        long tappedLands = battlefield.stream()
                .filter(c -> c != source && c.isLand() && c.isTapped()).count();
        long tokens = battlefield.stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype(subtype)).count();
        boolean graveyard = player.getCardsIn(ZoneType.Graveyard).stream()
                .anyMatch(c -> c.getName().equals(source.getName()));
        System.out.printf("TRACE sacrifice-token|%s|%s|%b|%b|%d|%d|%d%n",
                source.getName(), step, battlefield.contains(source), graveyard,
                tappedLands, game.getStack().size(), tokens);
    }

    private static void prepare(Game game, Player player) {
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        game.getAction().checkStateEffects(true);
    }

    private static void activate(Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        if (!ability.canPlay() || !((PlayerControllerAi) player.getController()).playWithRollback(ability, null)) {
            throw new AssertionError("Could not activate " + ability.getHostCard().getName() + ": " + ability);
        }
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            game.getAction().checkStateEffects(true);
            game.getStack().addAllTriggeredAbilitiesToStack();
        }
    }

    private static SpellAbility tokenAbility(Card source) {
        return source.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Token)
                .findFirst().orElseThrow();
    }

    private void run(String name, String land, int count, int x, String subtype) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        addCards(land, count, player);
        var source = addCard(name, player);
        source.setTapped(false);
        prepare(game, player);
        var ability = tokenAbility(source);
        if (x != 0) {
            ability.setXManaCostPaid(x);
        }
        trace(game, player, source, "before", subtype);
        activate(player, ability);
        trace(game, player, source, "paid", subtype);
        resolve(game);
        trace(game, player, source, "resolved", subtype);
    }

    private void pilot(String name, boolean vehicle) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        addCards("Plains", 2, player);
        var source = addCard("Country Roads", player);
        var host = addCard(name, player);
        source.setTapped(false);
        prepare(game, player);
        activate(player, tokenAbility(source));
        resolve(game);

        var pilot = player.getCreaturesInPlay().stream().filter(Card::isToken).findFirst().orElseThrow();
        if (pilot.getNetPower() != 1) {
            throw new AssertionError("Pilot power changed outside a crew or saddle cost");
        }
        var ability = host.getSpellAbilities().stream()
                .filter(a -> vehicle ? a.isCrew() : a.getApi() == ApiType.AlterAttribute)
                .findFirst().orElseThrow();
        activate(player, ability);
        resolve(game);
        boolean active = vehicle ? host.isCreature() : host.isSaddled();
        System.out.printf("TRACE sacrifice-token|pilot|%s|%b|%b%n", name, active, pilot.isTapped());
    }

    private void station() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var ship = addCard("Wurmwall Sweeper", player);
        var sulu = addCard("Sulu, Heroic Helmsman", player);
        prepare(game, player);
        var ability = ship.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.PutCounter)
                .findFirst().orElseThrow();
        activate(player, ability);
        resolve(game);
        System.out.printf("TRACE sacrifice-token|station|%d|%b%n",
                ship.getCounters(CounterEnumType.CHARGE), sulu.isTapped());
    }

    public static void main(String[] args) {
        try {
            var trace = new SacrificeTokenTrace();
            trace.initializeModel();
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                String[] row = line.split("\t");
                trace.run(row[0], row[1], Integer.parseInt(row[2]), Integer.parseInt(row[3]), row[4]);
            }
            trace.pilot("Irontread Crusher", true);
            trace.pilot("Bridled Bighorn", false);
            trace.station();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
