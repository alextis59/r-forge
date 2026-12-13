package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.Map;

/** Drive the pinned dungeon and initiative effects with reproducible branch and target choices. */
public final class InitiativeTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        int team = 0;
        for (Player player : game.getPlayers()) {
            player.setTeam(team++);
            player.setLife(20, null);
            for (int i = 0; i < 12; i++) addCardToZone("Forest", player, ZoneType.Library);
        }
        Player actor = game.getPlayers().getFirst();
        game.setStartingPlayer(actor);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolveTop(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveTop(game);
    }

    private static String room(Player player) {
        return player.getCardsIn(ZoneType.Command).stream()
                .filter(c -> c.getType().isDungeon()).findFirst()
                .map(Card::getCurrentRoom).orElse("none");
    }

    private static void take(Player player, String room, GameEntity target) {
        Game game = player.getGame();
        player.runWithController(() -> {
            game.getAction().takeInitiative(player, "CLB");
            finish(game);
            resolveTop(game);
            if (!room.equals(room(player))) {
                throw new AssertionError("Expected " + room + ", found " + room(player));
            }
            resolve(game);
        }, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public SpellAbility chooseSingleSpellForEffect(List<SpellAbility> abilities, SpellAbility sa,
                    String title, Map<String, Object> params) {
                return abilities.stream().filter(a -> room.equals(a.getParam("RoomName"))).findFirst()
                        .orElseThrow(() -> new AssertionError("Cannot choose " + room));
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (target != null && ability.usesTargeting() && room.equals(ability.getParam("RoomName"))) {
                        ability.setActivatingPlayer(player);
                        ability.resetTargets();
                        if (!ability.canTarget(target)) throw new AssertionError("Illegal room target");
                        ability.getTargets().add(target);
                        if (!ComputerUtil.playStack(ability, player, game)) {
                            throw new AssertionError("Could not stack dungeon room");
                        }
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
    }

    private static void nextUpkeep(Game game) {
        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.END_OF_TURN, phases.getPlayerTurn(), phases.getTurn());
        if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))) {
            throw new AssertionError("Could not begin the next upkeep");
        }
        finish(game);
    }

    private void forgePath() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card sneak = addCard("Aarakocra Sneak", actor);
        take(actor, "Secret Entrance", null);
        System.out.printf("TRACE initiative|entry|%s|%d%n", room(actor), actor.getCardsIn(ZoneType.Hand).size());
        take(actor, "Forge", sneak);
        System.out.printf("TRACE initiative|forge|%s|%d%n", room(actor), sneak.getCounters(CounterEnumType.P1P1));
        take(actor, "Trap!", opponent);
        System.out.printf("TRACE initiative|trap|%s|%d%n", room(actor), opponent.getLife());
        take(actor, "Archive", null);
        System.out.printf("TRACE initiative|archive|%s|%d%n", room(actor), actor.getCardsIn(ZoneType.Hand).size());

        Card bear = addCardToZone("Grizzly Bears", actor, ZoneType.Hand);
        game.getAction().moveToLibrary(bear, 0, null);
        take(actor, "Throne of the Dead Three", null);
        bear = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Grizzly Bears")).findFirst().orElseThrow();
        System.out.printf("TRACE initiative|throne|%s|%s|%d|%b|%d%n", room(actor), bear.getName(),
                bear.getCounters(CounterEnumType.P1P1), bear.hasKeyword(Keyword.HEXPROOF),
                actor.getCompletedDungeons().size());

        nextUpkeep(game);
        if (!bear.hasKeyword(Keyword.HEXPROOF)) throw new AssertionError("Hexproof expired too early");
        nextUpkeep(game);
        resolveTop(game);
        System.out.printf("TRACE initiative|next-upkeep|%s|%b|%d%n", room(actor),
                bear.hasKeyword(Keyword.HEXPROOF), actor.getCompletedDungeons().size());
    }

    private void lostWellPath() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst();
        take(actor, "Secret Entrance", null);
        take(actor, "Lost Well", null);
        System.out.printf("TRACE initiative|well|%s|%d%n", room(actor), actor.getScryThisTurn());
        take(actor, "Stash", null);
        Card treasure = actor.getCardsIn(ZoneType.Battlefield).getFirst();
        System.out.printf("TRACE initiative|stash|%s|%s%n", room(actor), treasure.getName());
        take(actor, "Catacombs", null);
        Card skeleton = actor.getCardsIn(ZoneType.Battlefield).getLast();
        System.out.printf("TRACE initiative|catacombs|%s|%s|%b%n", room(actor), skeleton.getName(),
                skeleton.hasKeyword(Keyword.MENACE));

        game = fixture();
        actor = game.getPlayers().getFirst();
        Card bear = addCard("Grizzly Bears", actor);
        take(actor, "Secret Entrance", null);
        take(actor, "Lost Well", null);
        take(actor, "Arena", bear);
        if (!bear.isGoadedBy(actor)) throw new AssertionError("Arena did not goad");
        nextUpkeep(game);
        if (!bear.isGoadedBy(actor)) throw new AssertionError("Goad expired too early");
        nextUpkeep(game);
        System.out.printf("TRACE initiative|arena|%s|%b%n", room(actor), bear.isGoadedBy(actor));
    }

    private void transfer() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        take(actor, "Secret Entrance", null);
        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, opponent, 2);
        Combat combat = new Combat(opponent);
        phases.setCombat(combat);
        for (int i = 0; i < 2; i++) {
            Card bear = addCard("Grizzly Bears", opponent);
            combat.addAttacker(bear, actor);
            combat.setBlocked(bear, false);
        }
        phases.devModeSet(PhaseType.COMBAT_DAMAGE, opponent, false, 2);
        if (!combat.assignCombatDamage(false)) throw new AssertionError("Combat assigned no damage");
        combat.dealAssignedDamage();
        finish(game);
        if (game.getHasInitiative() != actor) throw new AssertionError("Initiative passed before priority");
        System.out.printf("TRACE initiative|damage|%d|%d%n", game.getStack().size(), actor.getLife());
        resolveTop(game);
        if (game.getHasInitiative() != opponent) throw new AssertionError("Initiative did not pass");
        resolveTop(game);
        System.out.printf("TRACE initiative|transfer|%s|%s%n", room(actor), room(opponent));
    }

    private void whitePlume() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst();
        Card adventurer = addCard("White Plume Adventurer", actor), bear = addCard("Grizzly Bears", actor);
        finish(game);
        resolve(game);
        if (!actor.hasInitiative()) take(actor, "Secret Entrance", null);
        adventurer.setTapped(true);
        bear.setTapped(true);
        nextUpkeep(game);
        actor.runWithController(() -> resolve(game), new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public CardCollectionView chooseCardsForEffect(CardCollectionView cards, SpellAbility sa, String title,
                    int min, int max, boolean optional, Map<String, Object> params) {
                if (!cards.contains(bear)) throw new AssertionError("White Plume cannot untap Bear");
                return new CardCollection(bear);
            }
        });
        System.out.printf("TRACE initiative|white-plume-before|%b|%b%n", adventurer.isTapped(), bear.isTapped());
        for (String room : List.of("Lost Well", "Stash", "Catacombs", "Throne of the Dead Three")) {
            take(actor, room, null);
        }
        nextUpkeep(game);
        resolve(game);
        adventurer.setTapped(true);
        bear.setTapped(true);
        nextUpkeep(game);
        resolve(game);
        System.out.printf("TRACE initiative|white-plume-after|%b|%b%n", adventurer.isTapped(), bear.isTapped());
    }

    private void endStep() {
        for (boolean transfer : List.of(false, true)) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            addCard("Feywild Caretaker", actor);
            Card seer = addCard("Passageway Seer", actor);
            finish(game);
            resolve(game);
            if (!actor.hasInitiative()) take(actor, "Secret Entrance", null);
            var phases = game.getPhaseHandler();
            phases.devModeSet(PhaseType.MAIN2, actor, phases.getTurn());
            if (!phases.devAdvanceToPhase(PhaseType.END_OF_TURN, () -> resolve(game))) {
                throw new AssertionError("Could not begin the end step");
            }
            finish(game);
            if (game.getStack().size() != 2) {
                throw new AssertionError("Expected two end step triggers, found " + game.getStack().size());
            }
            if (transfer) take(opponent, "Secret Entrance", null);
            resolve(game);
            long dragons = actor.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(c -> c.getType().hasSubtype("Faerie") && c.getType().hasSubtype("Dragon")).count();
            System.out.printf("TRACE initiative|end-step%s|%d|%d%n", transfer ? "-transferred" : "",
                    dragons, seer.getCounters(CounterEnumType.P1P1));
        }
    }

    public static void main(String[] args) {
        InitiativeTrace trace = new InitiativeTrace();
        trace.initializeModel();
        trace.forgePath();
        trace.lostWellPath();
        trace.transfer();
        trace.whitePlume();
        trace.endStep();
    }
}
