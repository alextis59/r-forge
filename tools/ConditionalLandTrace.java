package forge.ai.simulation;

import forge.ai.LobbyPlayerAi;
import forge.deck.Deck;
import forge.game.Game;
import forge.game.GameRules;
import forge.game.GameStage;
import forge.game.GameType;
import forge.game.Match;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.RegisteredPlayer;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;

/** Exercise the original engine's land replacement and chosen-color code. */
public final class ConditionalLandTrace extends SimulationTest {
    private Game table(int count, boolean allied, int lastLife) {
        var players = new ArrayList<RegisteredPlayer>();
        for (int i = 0; i < count; i++) {
            var registered =
                    new RegisteredPlayer(new Deck()).setPlayer(new LobbyPlayerAi("Player " + i, null));
            registered.setTeamNumber(allied && i == 2 ? 0 : i);
            players.add(registered);
        }
        var rules = new GameRules(GameType.Constructed);
        var game = new Game(players, rules, new Match(rules, players, "Conditional lands"));
        game.setAge(GameStage.Play);
        game.getPlayers().get(count - 1).setLife(lastLife, null);
        return game;
    }

    private void play(Game game, Player player, String name, String position, int turn) {
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player, turn);
        game.getAction().checkStateEffects(true);
        var land = player.playLand(addCardToZone(name, player, ZoneType.Hand), null);
        if (land == null || !land.isInZone(ZoneType.Battlefield)) {
            throw new AssertionError("Land play failed: " + name + " " + position);
        }
        System.out.printf("TRACE conditional-land|%s|%s|%b|%b%n",
                name, position, land.isTapped(), land.hasChosenColor());
    }

    private void play(Game game, String name, String position) {
        play(game, game.getPlayers().get(0), name, position, 1);
    }

    private void sacrificeEntry(String name, String setup, int expectedSacrifices) {
        var game = table(2, false, 20);
        var player = game.getPlayers().getFirst();
        for (String land : setup.split(",")) {
            boolean tapped = land.startsWith("tapped ");
            addCard(tapped ? land.substring("tapped ".length()) : land, player).setTapped(tapped);
        }
        addCard("Lotus Cobra", player);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player, 1);
        game.getAction().checkStateEffects(true);
        player.playLand(addCardToZone(name, player, ZoneType.Hand), null);
        game.getStack().addAllTriggeredAbilitiesToStack();
        boolean entered = player.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c -> c.getName().equals(name));
        boolean graveyard = player.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals(name));
        long sacrifices = player.getCardsIn(ZoneType.Graveyard).stream().filter(c -> !c.getName().equals(name)).count();
        boolean canPlay = player.getLandsPlayedThisTurn() == 0;
        int landfall = game.getStack().size();
        if (entered != (expectedSacrifices > 0) || entered == graveyard || sacrifices != expectedSacrifices
                || canPlay || landfall != (entered ? 1 : 0)) throw new AssertionError(name + " " + setup);
        System.out.printf("TRACE conditional-land|sacrifice|%s|%s|%b|%b|%d|%b|%d%n",
                name, setup, entered, graveyard, sacrifices, canPlay, landfall);
    }

    private void moonAndNamesakes() {
        var game = table(2, false, 20);
        var player = game.getPlayers().getFirst();
        addCard("Blood Moon", game.getPlayers().getLast());
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player, 1);
        game.getAction().checkStateEffects(true);
        var vale = player.playLand(addCardToZone("Lotus Vale", player, ZoneType.Hand), null);
        boolean mountain = vale.isInZone(ZoneType.Battlefield) && vale.getType().hasSubtype("Mountain");
        int graveyard = player.getCardsIn(ZoneType.Graveyard).size();
        if (!mountain || graveyard != 0) throw new AssertionError("Blood Moon and Lotus Vale");
        System.out.printf("TRACE conditional-land|moon-sacrifice|%b|%d%n", mountain, graveyard);

        game = table(2, false, 20);
        player = game.getPlayers().getFirst();
        addCards("Sheltered Valley", 2, player);
        addCard("Sheltered Valley", game.getPlayers().getLast());
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player, 1);
        game.getAction().checkStateEffects(true);
        player.playLand(addCardToZone("Sheltered Valley", player, ZoneType.Hand), null);
        int own = player.getCardsIn(ZoneType.Battlefield).size();
        int removed = player.getCardsIn(ZoneType.Graveyard).size();
        int opposing = game.getPlayers().getLast().getCardsIn(ZoneType.Battlefield).size();
        if (own != 1 || removed != 2 || opposing != 1) throw new AssertionError("Sheltered Valley");
        System.out.printf("TRACE conditional-land|sheltered-valley|%d|%d|%d%n", own, removed, opposing);
    }

    private void shelteredUpkeep(String setup, boolean addLand, int expectedTriggers, int expectedLife) {
        var game = table(2, false, 20);
        var player = game.getPlayers().getFirst();
        for (String land : setup.split(",")) addCard(land, player);
        var phase = game.getPhaseHandler();
        phase.devModeSet(PhaseType.UNTAP, player, 1);
        game.getAction().checkStateEffects(true);
        if (!phase.devAdvanceToPhase(PhaseType.UPKEEP, null)) throw new AssertionError("could not start upkeep");
        game.getStack().addAllTriggeredAbilitiesToStack();
        int pending = game.getStack().size();
        if (addLand) addCard("Forest", player);
        if (!game.getStack().isEmpty()) game.getStack().resolveStack();
        int life = player.getLife();
        if (life != expectedLife || pending != expectedTriggers) throw new AssertionError("Sheltered Valley: " + life + " life, " + pending + " triggers");
        System.out.printf("TRACE conditional-land|sheltered-upkeep|%s|%b|%d|%d%n", setup, addLand, pending, life);
    }

    private void tradingPostDamage() {
        var game = table(2, false, 20);
        var defender = game.getPlayers().getLast();
        var attacker = game.getPlayers().getFirst();
        var post = addCard("Balduvian Trading Post", defender);
        var forest = addCard("Forest", defender);
        var goblin = addCard("Raging Goblin", attacker);
        var bears = addCard("Grizzly Bears", attacker);
        var phase = game.getPhaseHandler();
        phase.devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, attacker, 1);
        var combat = new forge.game.combat.Combat(attacker);
        phase.setCombat(combat);
        combat.addAttacker(goblin, defender);
        game.getAction().checkStateEffects(true);
        var damage = post.getSpellAbilities().stream().filter(a -> a.getApi() == forge.game.ability.ApiType.DealDamage).findFirst().orElseThrow();
        damage.setActivatingPlayer(defender);
        boolean otherLegal = damage.canTarget(bears);
        phase.setPriority(defender);
        if (otherLegal || !damage.canTarget(goblin) || !((forge.ai.PlayerControllerAi)defender.getController())
                .playWithRollback(damage, a -> a.getTargets().add(goblin))) throw new AssertionError("Trading Post damage");
        game.getStack().resolveStack();
        game.getAction().checkStateEffects(true);
        boolean died = attacker.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals("Raging Goblin"));
        if (!died || !post.isTapped() || !forest.isTapped()) throw new AssertionError("Trading Post payment");
        System.out.printf("TRACE conditional-land|trading-post-damage|%b|%b|%b%n", otherLegal, died, post.isTapped());
    }

    private void run(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            String[] row = line.split("\t");
            String name = row[1];
            switch (row[0]) {
                case "opponents" -> {
                    play(table(2, false, 20), name, "duel");
                    play(table(3, false, 20), name, "two opponents");
                }
                case "life" -> {
                    play(table(3, false, 13), name, "lowest life 13");
                    play(table(3, false, 14), name, "lowest life 14");
                }
                case "sacrifice" -> {
                    sacrificeEntry(name, row[2], Integer.parseInt(row[4]));
                    sacrificeEntry(name, row[3], 0);
                }
                default -> throw new AssertionError("Unknown fixture: " + line);
            }
        }
        moonAndNamesakes();
        shelteredUpkeep("Sheltered Valley,Plains,Island", false, 1, 21);
        shelteredUpkeep("Sheltered Valley,Plains,Island", true, 1, 20);
        shelteredUpkeep("Sheltered Valley,Plains,Island,Forest", false, 0, 20);
        tradingPostDamage();
        play(table(3, true, 20), "Luxury Suite", "one opponent and an ally");
        var conceded = table(3, false, 20);
        conceded.getPlayers().get(2).concede();
        play(conceded, "Luxury Suite", "one opponent conceded");

        play(table(3, true, 13), "Abandoned Campground", "ally at 13");
        var lowPlayer = table(3, false, 13);
        lowPlayer.getPlayers().get(2).concede();
        play(lowPlayer, "Abandoned Campground", "low player conceded");
        var controller = table(3, false, 20);
        controller.getPlayers().get(0).setLife(13, null);
        play(controller, "Abandoned Campground", "controller at 13");

        for (int ownTurn = 1; ownTurn <= 4; ownTurn++) {
            var game = table(2, false, 20);
            var player = game.getPlayers().get(0);
            game.setStartingPlayer(player);
            game.getPhaseHandler().setupFirstTurn(player, null);
            for (int i = 1; i < ownTurn; i++) {
                player.incrementTurn();
            }
            play(game, player, "Captivating Crossroads", "starter turn " + ownTurn, 2 * ownTurn - 1);
        }
        var game = table(2, false, 20);
        var first = game.getPlayers().get(0);
        game.setStartingPlayer(first);
        game.getPhaseHandler().setupFirstTurn(first, null);
        var second = game.getPlayers().get(1);
        second.incrementTurn();
        play(game, second, "Captivating Crossroads", "non-starter turn 1", 2);
    }

    public static void main(String[] args) {
        try {
            var trace = new ConditionalLandTrace();
            trace.initializeModel();
            trace.run(Path.of(args[0]));
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
