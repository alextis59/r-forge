package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.LobbyPlayerAi;
import forge.ai.PlayerControllerAi;
import forge.deck.Deck;
import forge.game.ability.AbilityKey;
import forge.game.Game;
import forge.game.GameRules;
import forge.game.GameStage;
import forge.game.GameType;
import forge.game.Match;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.RegisteredPlayer;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/** Use the pinned card scripts, mana payment and turn progression. */
public final class ManaUntapTrace extends SimulationTest {
    private Game fixture(String name) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        actor.setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        game.setStartingPlayer(actor);
        addCard(name, actor);
        addCardToZone("Forest", actor, ZoneType.Library);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        finish(game);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static Card land(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void tap(Card land, String produced, String color) {
        Player player = land.getController();
        SpellAbility ability = land.getManaAbilities().stream().filter(a -> produced.equals(a.getParam("Produced"))).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        ability.getManaPart().setExpressChoice(color);
        if (!ComputerUtil.playNoStack(player, ability, player.getGame(), false)) throw new AssertionError(land);
        finish(player.getGame());
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void nextUpkeep(Game game, Player expected) {
        resolve(game);
        var phase = game.getPhaseHandler();
        phase.devModeSet(PhaseType.END_OF_TURN, phase.getPlayerTurn(), phase.getTurn());
        if (!phase.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))
                || phase.getPlayerTurn() != expected) throw new AssertionError("could not start next upkeep");
    }

    private static void nextOwnUpkeep(Game game) {
        nextUpkeep(game, game.getPlayers().getLast());
        nextUpkeep(game, game.getPlayers().getFirst());
    }

    private static void play(Player player, Card card, Consumer<SpellAbility> choice) {
        SpellAbility ability = card.getFirstSpellAbility();
        ability.setActivatingPlayer(player);
        player.getGame().getPhaseHandler().setPriority(player);
        if (!((PlayerControllerAi)player.getController()).playWithRollback(ability, choice)) {
            throw new AssertionError("could not play " + card);
        }
        finish(player.getGame());
    }

    private void slowLands(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            String[] row = line.split("\t");
            String name = row[0];
            for (String color : List.of("C", row[1], row[2])) {
                Game game = fixture(name);
                Player actor = game.getPlayers().getFirst();
                Card land = land(actor, name);
                tap(land, color.equals("C") ? "C" : "Combo " + row[1] + " " + row[2], color);
                int mana = actor.getManaPool().getAmountOfColor(forge.card.mana.ManaAtom.fromName(color));
                if (!game.getStack().isEmpty()) throw new AssertionError("mana used the stack");
                nextOwnUpkeep(game);
                boolean first = land.isTapped();
                nextOwnUpkeep(game);
                boolean second = land.isTapped();
                if (mana != 1 || first == color.equals("C") || second) throw new AssertionError(name + " " + color);
                System.out.printf("TRACE mana-untap|slow|%s|%s|%d|%b|%b%n", name, color, mana, first, second);
            }
        }
    }

    private void payment() {
        String name = "Cloudcrest Lake";
        Game game = fixture(name);
        Player actor = game.getPlayers().getFirst();
        Card land = land(actor, name);
        play(actor, addCardToZone("Opt", actor, ZoneType.Hand), null);
        nextOwnUpkeep(game);
        boolean afterPayment = land.isTapped();

        game = fixture(name);
        actor = game.getPlayers().getFirst();
        land = land(actor, name);
        play(actor, addCardToZone("Opt", actor, ZoneType.Hand), null);
        resolve(game);
        land.untap();
        boolean bySpell = land.isTapped();
        tap(land, "C", "C");
        nextOwnUpkeep(game);
        boolean afterColorless = land.isTapped();
        if (!afterPayment || bySpell || !afterColorless) throw new AssertionError("spell payment");
        System.out.printf("TRACE mana-untap|payment|%b|%b|%b%n", bySpell, afterColorless, afterPayment);
    }

    private void skipped() {
        String name = "Cinder Marsh";
        Game game = fixture(name);
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card land = land(actor, name);
        tap(land, "Combo B R", "R");
        nextUpkeep(game, opponent);
        Card stasis = addCard("Stasis", opponent);
        finish(game);
        nextUpkeep(game, actor);
        boolean skipped = land.isTapped();
        game.getAction().moveToGraveyard(stasis, null);
        finish(game);
        nextOwnUpkeep(game);
        boolean firstUntap = land.isTapped();
        nextOwnUpkeep(game);
        boolean subsequent = land.isTapped();
        System.out.printf("TRACE mana-untap|skip|%b|%b|%b%n", skipped, firstUntap, subsequent);
        if (!skipped || !firstUntap || subsequent) throw new AssertionError("Stasis and the colored mana ability");
    }

    private void visits() {
        String name = "Rootwater Depths";
        Game game = fixture(name);
        Player actor = game.getPlayers().getFirst();
        Card land = land(actor, name);
        tap(land, "Combo U B", "U");
        land.phase(false);
        finish(game);
        nextOwnUpkeep(game);
        boolean phasedTapped = land.isTapped();
        nextOwnUpkeep(game);
        boolean phasedAfter = land.isTapped();

        game = fixture(name);
        actor = game.getPlayers().getFirst();
        land = land(actor, name);
        tap(land, "Combo U B", "U");
        land = actor.playLand(game.getAction().moveToHand(land, null), null);
        tap(land, "C", "C");
        nextOwnUpkeep(game);
        boolean returnedTapped = land.isTapped();
        if (!phasedTapped || phasedAfter || returnedTapped) throw new AssertionError("battlefield visits");
        System.out.printf("TRACE mana-untap|visits|%b|%b|%b%n", phasedTapped, phasedAfter, returnedTapped);
    }

    private void controller() {
        String name = "Mogg Hollows";
        Game game = fixture(name);
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card land = land(actor, name);
        tap(land, "Combo R G", "R");
        addCards("Island", 6, opponent);
        play(opponent, addCardToZone("Confiscate", opponent, ZoneType.Hand), a -> a.getTargets().add(land));
        resolve(game);
        boolean controlled = land(opponent, name).isTapped();
        nextUpkeep(game, opponent);
        boolean afterUntap = land(opponent, name).isTapped();
        if (!controlled || afterUntap) throw new AssertionError("control and untap");
        System.out.printf("TRACE mana-untap|control|%b|%b%n", controlled, afterUntap);
    }

    private void paradise() {
        String name = "Undiscovered Paradise";
        Game game = fixture(name);
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card land = land(actor, name);
        tap(land, "Any", "G");
        nextUpkeep(game, opponent);
        boolean duringOpponentsTurn = land(actor, name).isTapped();
        nextUpkeep(game, actor);
        boolean inHand = actor.getCardsIn(ZoneType.Hand).stream().anyMatch(c -> c.getName().equals(name));
        int stack = game.getStack().size();
        if (!duringOpponentsTurn || !inHand || stack != 0) throw new AssertionError(name);
        System.out.printf("TRACE mana-untap|paradise|%b|%b|%d%n", duringOpponentsTurn, inHand, stack);

        game = fixture(name);
        actor = game.getPlayers().getFirst();
        opponent = game.getPlayers().getLast();
        Card stolen = land(actor, name);
        tap(stolen, "Any", "G");
        addCards("Island", 6, opponent);
        play(opponent, addCardToZone("Confiscate", opponent, ZoneType.Hand), a -> a.getTargets().add(stolen));
        resolve(game);
        if (!land(opponent, name).isTapped()) throw new AssertionError(name);
        nextUpkeep(game, opponent);
        boolean ownersHand = actor.getCardsIn(ZoneType.Hand).stream().anyMatch(c -> c.getName().equals(name));
        boolean controllersHand = opponent.getCardsIn(ZoneType.Hand).stream().anyMatch(c -> c.getName().equals(name));
        if (!ownersHand || controllersHand) throw new AssertionError(name + " control");
        System.out.printf("TRACE mana-untap|paradise-control|%b|%b%n", ownersHand, controllersHand);
    }

    private void poison() {
        for (String name : List.of("Noxious Bayou", "Mox Poison")) {
            boolean mox = name.equals("Mox Poison");
            for (boolean blocked : List.of(false, true)) {
                Game game = fixture(name);
                Player actor = game.getPlayers().getFirst();
                if (blocked) {
                    addCard("Solemnity", game.getPlayers().getLast());
                    finish(game);
                }
                tap(land(actor, name), mox ? "Any" : "Combo B G", "B");
                int poison = actor.getPoisonCounters();
                int stack = game.getStack().size();
                if (poison != (blocked ? 0 : mox ? 2 : 1) || stack != 0) throw new AssertionError(name);
                System.out.printf("TRACE mana-untap|poison|%s|%b|%d|%d%n", name, blocked, poison, stack);
            }
        }
    }

    private void team() {
        String name = "Cloudcrest Lake";
        var players = new ArrayList<RegisteredPlayer>();
        for (int i = 0; i < 4; i++) {
            var registered = new RegisteredPlayer(new Deck()).setPlayer(new LobbyPlayerAi("Player " + i, null));
            registered.setTeamNumber(i / 2);
            players.add(registered);
        }
        var rules = new GameRules(GameType.Constructed);
        rules.addAppliedVariant(GameType.TwoHeadedGiant);
        var game = new Game(players, rules, new Match(rules, players, "Shared untap"));
        game.setAge(GameStage.Play);
        Player lead = game.getPlayers().get(0), partner = game.getPlayers().get(1), otherLead = game.getPlayers().get(2);
        game.setStartingPlayer(lead);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, lead, 1);
        for (Player player : List.of(lead, partner)) tap(addCard(name, player), "Combo W U", "U");
        for (int round = 1; round <= 2; round++) {
            nextUpkeep(game, otherLead);
            nextUpkeep(game, lead);
            boolean leadTapped = land(lead, name).isTapped(), partnerTapped = land(partner, name).isTapped();
            System.out.printf("TRACE mana-untap|team|%d|%b|%b%n", round, leadTapped, partnerTapped);
            if (leadTapped != (round == 1) || !partnerTapped) throw new AssertionError("shared untap " + round);
        }
    }

    private void landLocks() {
        String[][] cases = {
            {"Bontu's Last Reckoning", "Swamp"},
            {"Kefnet's Last Word", "Island"},
            {"Kefnet's Last Word", "Island", "fizzle"},
            {"Oketra's Last Mercy", "Plains"},
            {"Rhonas's Last Stand", "Forest"},
        };
        for (String[] row : cases) {
            String name = row[0];
            boolean fizzle = row.length == 3;
            Game game = fixture("Command Tower");
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            actor.setStartingLife(40);
            actor.setLife(9, null);
            addCards(row[1], 4, actor);
            Card artifact = addCard("Sol Ring", actor);
            Card bears = addCard("Grizzly Bears", opponent);
            Card citadel = addCard("Darksteel Citadel", opponent);
            Card opposingLand = addCard("Mountain", opponent);
            for (Card permanent : List.of(artifact, citadel, opposingLand)) permanent.setTapped(true);
            play(actor, addCardToZone(name, actor, ZoneType.Hand), name.startsWith("Kefnet") ? a -> a.getTargets().add(citadel) : null);
            if (fizzle) game.getAction().exile(citadel, null, null);
            resolve(game);
            boolean bearsAlive = opponent.getCardsIn(ZoneType.Battlefield).contains(bears);
            boolean controlsCitadel = actor.getCardsIn(ZoneType.Battlefield).contains(citadel);
            boolean snake = actor.getCardsIn(ZoneType.Battlefield).stream().anyMatch(
                    c -> c.isToken() && c.getType().hasSubtype("Snake") && c.getNetPower() == 5 && c.getNetToughness() == 4);
            int life = actor.getLife();

            Card late = addCard("Mountain", actor);
            late.setTapped(true);
            nextOwnUpkeep(game);
            boolean lateTapped = late.isTapped(), artifactTapped = artifact.isTapped(), opposingTapped = opposingLand.isTapped();
            boolean stolenTapped = controlsCitadel && citadel.isTapped();
            nextOwnUpkeep(game);
            boolean expired = !late.isTapped();
            System.out.printf("TRACE mana-untap|land-lock|%s|%b|%b|%b|%b|%d|%b|%b|%b|%b|%b%n",
                    name, fizzle, bearsAlive, controlsCitadel, snake, life, lateTapped, artifactTapped, opposingTapped, stolenTapped, expired);
        }
    }

    private void landLockSkipped() {
        Game game = fixture("Forest");
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card forest = land(actor, "Forest");
        addCards("Forest", 2, actor);
        play(actor, addCardToZone("Rhonas's Last Stand", actor, ZoneType.Hand), null);
        resolve(game);
        forest.setTapped(true);
        forest.untap();
        boolean manual = forest.isTapped();
        forest.setTapped(true);

        nextUpkeep(game, opponent);
        Card stasis = addCard("Stasis", opponent);
        finish(game);
        nextUpkeep(game, actor);
        boolean skipped = forest.isTapped();
        game.getAction().moveToGraveyard(stasis, null);
        finish(game);
        nextOwnUpkeep(game);
        boolean locked = forest.isTapped();
        nextOwnUpkeep(game);
        boolean subsequent = forest.isTapped();
        System.out.printf("TRACE mana-untap|land-lock-skipped|%b|%b|%b|%b%n", manual, skipped, locked, subsequent);
    }

    private void arenaHaste() {
        Game game = fixture("Mountain");
        Player actor = game.getPlayers().getFirst();
        Card arena = actor.playLand(addCardToZone("Arena of Glory", actor, ZoneType.Hand), null);
        tap(arena, "R R", "R");
        int units = actor.getManaPool().getAmountOfColor(forge.card.mana.ManaAtom.fromName("R"));
        play(actor, addCardToZone("Goblin Piker", actor, ZoneType.Hand), null);
        resolve(game);
        boolean haste = land(actor, "Goblin Piker").hasKeyword(Keyword.HASTE);
        nextOwnUpkeep(game);
        boolean expired = !land(actor, "Goblin Piker").hasKeyword(Keyword.HASTE);
        boolean first = arena.isTapped();
        nextOwnUpkeep(game);
        boolean second = arena.isTapped();
        System.out.printf("TRACE mana-untap|arena|%d|%b|%b|%b|%b%n", units, haste, expired, first, second);
    }

    private void hallHaste() {
        Game game = fixture("Hall of the Bandit Lord");
        Player actor = game.getPlayers().getFirst();
        addCard("Forest", actor);
        play(actor, addCardToZone("Grizzly Bears", actor, ZoneType.Hand), null);
        resolve(game);
        Card bears = land(actor, "Grizzly Bears");
        int life = actor.getLife();
        boolean granted = bears.hasKeyword(Keyword.HASTE);
        nextUpkeep(game, game.getPlayers().getLast());
        boolean kept = bears.hasKeyword(Keyword.HASTE);
        Card returned = game.getAction().moveToPlay(game.getAction().moveToHand(bears, null), null, AbilityKey.newMap());
        System.out.printf("TRACE mana-untap|hall|%d|%b|%b|%b%n", life, granted, kept, returned.hasKeyword(Keyword.HASTE));
    }

    private void orbHaste() {
        for (String spell : List.of("Goblin Piker", "Shivan Dragon")) {
            Game game = fixture("Carnelian Orb of Dragonkind");
            Player actor = game.getPlayers().getFirst();
            addCards("Mountain", spell.equals("Goblin Piker") ? 1 : 5, actor);
            play(actor, addCardToZone(spell, actor, ZoneType.Hand), null);
            resolve(game);
            Card body = land(actor, spell);
            boolean granted = body.hasKeyword(Keyword.HASTE);
            nextUpkeep(game, game.getPlayers().getLast());
            System.out.printf("TRACE mana-untap|orb|%s|%b|%b%n", spell, granted, !body.hasKeyword(Keyword.HASTE));
        }
    }

    private void servantHaste() {
        Game game = fixture("Generator Servant");
        Player actor = game.getPlayers().getFirst();
        Card servant = land(actor, "Generator Servant");
        servant.setSickness(false);
        tap(servant, "C", "C");
        play(actor, addCardToZone("Springleaf Drum", actor, ZoneType.Hand), null);
        resolve(game);
        int remaining = actor.getManaPool().getAmountOfColor(forge.card.mana.ManaAtom.fromName("C"));
        boolean artifactHaste = land(actor, "Springleaf Drum").hasKeyword(Keyword.HASTE);

        addCard("Mountain", actor);
        play(actor, addCardToZone("Goblin Piker", actor, ZoneType.Hand), null);
        resolve(game);
        boolean creatureHaste = land(actor, "Goblin Piker").hasKeyword(Keyword.HASTE);
        System.out.printf("TRACE mana-untap|servant|%d|%b|%b%n", remaining, artifactHaste, creatureHaste);
    }

    public static void main(String[] args) throws Exception {
        var trace = new ManaUntapTrace();
        trace.initializeModel();
        trace.slowLands(Path.of(args[0]));
        trace.payment();
        trace.skipped();
        trace.visits();
        trace.controller();
        trace.paradise();
        trace.poison();
        trace.team();
        trace.landLocks();
        trace.landLockSkipped();
        trace.arenaHaste();
        trace.hallHaste();
        trace.orbHaste();
        trace.servantHaste();
    }
}
