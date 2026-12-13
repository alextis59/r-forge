package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;

import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

/** Drive the original land-entry trigger, transforming face, and filtered Dig effects. */
public final class TwistsAndTurnsTrace extends SimulationTest {
    private Game fixture(String... topFirst) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        actor.setTeam(0);
        opponent.setTeam(1);
        actor.setLife(20, null);
        opponent.setLife(20, null);
        for (String name : topFirst) addCardToZone(name, actor, ZoneType.Library);
        game.setStartingPlayer(actor);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        return game;
    }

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

    private Card enter(Player player, String name) {
        Game game = player.getGame();
        Card host = game.getAction().moveToPlay(addCardToZone(name, player, ZoneType.Hand), null, AbilityKey.newMap());
        finish(game);
        return host;
    }

    private static void play(Player player, SpellAbility ability) {
        Game game = player.getGame();
        ability.setActivatingPlayer(player);
        game.getPhaseHandler().setPriority(player);
        if (!ComputerUtil.playStack(ability, player, game)) throw new AssertionError("Could not play " + ability);
        finish(game);
    }

    private static PlayerControllerAi choice(Player actor, boolean decline) {
        return new PlayerControllerAi(actor.getGame(), actor, actor.getLobbyPlayer()) {
            @Override
            public <T extends GameEntity> List<T> chooseEntitiesForEffect(
                    FCollectionView<T> options, int min, int max, DelayedReveal reveal,
                    SpellAbility sa, String title, Player targetedPlayer, Map<String, Object> params) {
                if (sa.getApi() == ApiType.Dig) {
                    if (reveal != null) reveal(reveal);
                    return decline ? List.of() : options.stream().limit(max).toList();
                }
                return super.chooseEntitiesForEffect(options, min, max, reveal, sa, title, targetedPlayer, params);
            }
        };
    }

    private void transform(boolean losesLand) {
        Game game = fixture("Forest", "Forest", "Forest", "Forest", "Forest", "Forest");
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        addCard("Grizzly Bears", actor);
        Card forest = addCard("Forest", actor);
        for (int i = 1; i < 5; i++) addCard("Forest", actor);
        finish(game);
        Card host = enter(actor, "Twists and Turns");
        if (game.getStack().size() != 1) throw new AssertionError("Expected the entry explore ability");
        resolve(game);
        if (!losesLand) {
            System.out.printf("TRACE twists|enter|%d|%d|%d%n", actor.getNumExploredThisTurn(),
                    actor.getScryThisTurn(), actor.getCardsIn(ZoneType.Hand).size());
        }
        enter(opponent, "Forest");
        enter(actor, "Forest");
        if (!losesLand) System.out.printf("TRACE twists|six-lands|%d%n", game.getStack().size());

        enter(actor, "Forest");
        if (game.getStack().size() != 1) throw new AssertionError("Expected the seventh land trigger");
        if (losesLand) {
            game.getAction().moveToGraveyard(forest, null);
            finish(game);
            resolve(game);
            System.out.printf("TRACE twists|lost-seventh|%s%n", game.getCardState(host).getName());
        } else {
            enter(actor, "Forest");
            if (game.getStack().size() != 2) throw new AssertionError("Expected both land triggers");
            resolve(game);
            Card maze = game.getCardState(host);
            if (host.getId() != maze.getId()) throw new AssertionError("Transform should preserve the card");
            var mana = maze.getManaAbilities().getFirst();
            mana.setActivatingPlayer(actor);
            if (!((PlayerControllerAi) actor.getController()).playWithRollback(mana, unused -> {})) {
                throw new AssertionError("Mycoid Maze could not activate its mana ability");
            }
            long lands = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isLand).count();
            System.out.printf("TRACE twists|two-triggers|%s|%d|%d%n", maze.getName(), lands,
                    actor.getManaPool().totalMana());
        }
    }

    private void maze(boolean decline) {
        Game game = fixture("Forest", "Hill Giant", "Lightning Bolt", "Mountain", "Island");
        Player actor = game.getPlayers().getFirst();
        Card maze = addCard("Twists and Turns", actor);
        for (int i = 0; i < 4; i++) addCard("Forest", actor);
        finish(game);
        if (!maze.changeCardState("Transform", null, null)) throw new AssertionError("Could not transform the Maze");
        play(actor, maze.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.Dig).findFirst().orElseThrow());
        actor.runWithController(() -> resolve(game), choice(actor, decline));
        var hand = actor.getCardsIn(ZoneType.Hand);
        var library = actor.getCardsIn(ZoneType.Library);
        if (decline) {
            System.out.printf("TRACE twists|decline|%d|%d|%s%n", hand.size(), library.size(), library.getFirst().getName());
        } else {
            var bottom = library.stream().skip(1).map(Card::getName).sorted().collect(Collectors.joining(","));
            System.out.printf("TRACE twists|keep|%s|%d|%s|%s%n", hand.getFirst().getName(), library.size(),
                    library.getFirst().getName(), bottom);
        }
    }

    private void uncoveredClues() {
        Game game = fixture("Lightning Bolt", "Forest", "Grizzly Bears", "Unsummon", "Island");
        Player actor = game.getPlayers().getFirst();
        for (int i = 0; i < 3; i++) addCard("Island", actor);
        finish(game);
        play(actor, addCardToZone("Uncovered Clues", actor, ZoneType.Hand).getFirstSpellAbility());
        actor.runWithController(() -> resolve(game), choice(actor, false));
        var hand = actor.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE twists|uncovered-clues|%s|%s%n", hand, actor.getCardsIn(ZoneType.Library).getFirst().getName());
    }

    private void collectedCompany(boolean cage) {
        Game game = fixture("Mountain", "Soul Warden", "Hill Giant", "Mountain", "Soul Warden", "Forest", "Island");
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        for (int i = 0; i < 4; i++) addCard("Forest", actor);
        if (cage) addCard("Grafdigger's Cage", opponent);
        finish(game);
        play(actor, addCardToZone("Collected Company", actor, ZoneType.Hand).getFirstSpellAbility());
        actor.runWithController(() -> resolve(game), choice(actor, false));
        long creatures = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count();
        var library = actor.getCardsIn(ZoneType.Library);
        if (cage) {
            System.out.printf("TRACE twists|cage|%d|%d|%s%n", creatures, library.size(), library.getFirst().getName());
        } else {
            System.out.printf("TRACE twists|company|%d|%d|%s%n", creatures, actor.getLife(), library.getFirst().getName());
        }
    }

    private void ooze() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        addCard("Forest", actor);
        addCard("Forest", actor);
        Card host = enter(actor, "Scavenging Ooze");
        for (String name : List.of("Grizzly Bears", "Lightning Bolt")) {
            Card target = addCardToZone(name, opponent, ZoneType.Graveyard);
            var ability = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.ChangeZone).findFirst().orElseThrow();
            ability.resetTargets();
            ability.getTargets().add(target);
            play(actor, ability);
            resolve(game);
            if (host.isTapped()) throw new AssertionError("Scavenging Ooze does not tap to activate");
        }
        System.out.printf("TRACE twists|ooze|%d|%d|%d%n", host.getCounters(CounterEnumType.P1P1),
                actor.getLife(), opponent.getCardsIn(ZoneType.Exile).size());
    }

    public static void main(String[] args) {
        TwistsAndTurnsTrace trace = new TwistsAndTurnsTrace();
        trace.initializeModel();
        trace.transform(true);
        trace.transform(false);
        trace.maze(true);
        trace.maze(false);
        trace.uncoveredClues();
        trace.collectedCompany(true);
        trace.collectedCompany(false);
        trace.ooze();
    }
}
