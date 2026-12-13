package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameEntityCounterTable;
import forge.game.ability.AbilityFactory;
import forge.game.ability.AbilityKey;
import forge.game.ability.effects.MillEffect;
import forge.game.card.Card;
import forge.game.card.CardDamageTable;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class MoonshadowFogTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        one.setLife(20, null);
        two.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, 1);
        return game;
    }

    private Card moon(Player player) {
        Card host = addCardToZone("Moonshadow", player, ZoneType.Hand);
        Card entered = player.getGame().getAction().moveToPlay(host, null, AbilityKey.newMap());
        finish(player.getGame());
        if (minus(entered) != 6) throw new AssertionError("Expected six entry counters");
        return entered;
    }

    private static int minus(Card host) {
        return host.getCounters(CounterEnumType.M1M1);
    }

    private void library(Player player, String... topFirst) {
        for (String name : List.of(topFirst).reversed()) {
            Card card = addCardToZone(name, player, ZoneType.Library);
            player.getGame().getAction().moveToLibrary(card, 0, null);
        }
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            resolveTop(game);
        }
    }

    private static void resolveTop(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private void cast(Player player, String name, GameEntity target) {
        Card card = addCardToZone(name, player, ZoneType.Hand);
        SpellAbility ability = card.getFirstSpellAbility();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            if (target != null) {
                cast.resetTargets();
                cast.getTargets().add(target);
            }
        })) throw new AssertionError("Could not cast " + name);
        finish(player.getGame());
    }

    private static void mill(Player player, Card cause, int count) {
        SpellAbility mill = AbilityFactory.getAbility("DB$ Mill | Defined$ You | NumCards$ " + count, cause);
        mill.setActivatingPlayer(player);
        new MillEffect().resolve(mill);
        finish(player.getGame());
    }

    private void millBatch() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = moon(one), opposing = moon(two);
        library(one, "Forest", "Grizzly Bears", "Shock", "Shock");
        mill(one, host, 3);
        int triggers = game.getStack().size();
        resolve(game);
        mill(one, host, 1);
        if (!game.getStack().isEmpty()) throw new AssertionError("An instant triggered Moonshadow");
        System.out.printf("TRACE moonshadow-fog|mill|%d|%d|%d%n", triggers, minus(host), minus(opposing));
    }

    private void discard() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        Card host = moon(one);
        addCards("Mountain", 2, one);
        addCardToZone("Island", one, ZoneType.Hand);
        addCardToZone("Grizzly Bears", one, ZoneType.Hand);
        library(one, "Mountain", "Mountain", "Mountain", "Mountain");
        cast(one, "Cathartic Reunion", null);
        int stack = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE moonshadow-fog|discard|%d|%d%n", stack, minus(host));
    }

    private void deaths(boolean teysa) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = moon(one);
        addCard("Darksteel Myr", one);
        addCard("Ornithopter", one);
        addCard("Memnite", one);
        addCard("Sol Ring", two);
        if (teysa) addCard("Teysa Karlov", one);
        addCards("Mountain", 4, one);
        cast(one, "Shatterstorm", null);
        resolveTop(game);
        int stack = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE moonshadow-fog|deaths-%s|%d|%d%n",
                teysa ? "teysa" : "ordinary", stack, minus(host));
    }

    private void exile() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = moon(one);
        addCard("Rest in Peace", two);
        finish(game);
        library(one, "Forest", "Grizzly Bears");
        mill(one, host, 2);
        if (!game.getStack().isEmpty()) throw new AssertionError("Exile triggered Moonshadow");
        System.out.printf("TRACE moonshadow-fog|exile|%d|%d%n",
                one.getCardsIn(ZoneType.Exile).size(), minus(host));
    }

    private void tokenAndDeparture() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = moon(one);
        addCards("Plains", 6, one);
        addCard("Mountain", one);
        addCard("Grizzly Bears", two);
        cast(one, "Raise the Alarm", null);
        resolve(game);
        Card soldier = one.getCreaturesInPlay().stream().filter(Card::isToken).findFirst().orElseThrow();
        cast(one, "Shock", soldier);
        resolveTop(game);
        if (!game.getStack().isEmpty()) throw new AssertionError("A token triggered Moonshadow");
        int counters = minus(host);
        cast(one, "Wrath of God", null);
        resolveTop(game);
        System.out.printf("TRACE moonshadow-fog|token-and-departure|%d|%d%n", counters, game.getStack().size());
    }

    private void ownership() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = moon(one), opposing = moon(two), bear = addCard("Grizzly Bears", one);
        addCards("Mountain", 4, two);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, two, 1);
        cast(two, "Act of Treason", bear);
        resolve(game);
        if (!bear.getController().equals(two)) throw new AssertionError("Act of Treason failed");
        cast(two, "Shock", bear);
        resolve(game);
        System.out.printf("TRACE moonshadow-fog|ownership|%d|%d%n", minus(host), minus(opposing));
    }

    private void newVisit() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        Card host = moon(one);
        library(one, "Forest");
        mill(one, host, 1);
        Card hand = game.getAction().moveToHand(host, null);
        Card returned = game.getAction().moveToPlay(hand, null, AbilityKey.newMap());
        finish(game);
        resolve(game);
        System.out.printf("TRACE moonshadow-fog|new-visit|%d%n", minus(returned));
    }

    private static void combatDamage(Game game, CardDamageTable hits) {
        game.getAction().dealDamage(true, hits, new CardDamageTable(), new GameEntityCounterTable(), null);
        finish(game);
    }

    private void fog() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card knight = addCard("Youthful Knight", one), giant = addCard("Hill Giant", one);
        Card bear = addCard("Grizzly Bears", two);
        addCard("Forest", two);
        addCard("Mountain", one);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, one, false);
        cast(two, "Fog", null);
        resolve(game);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_FIRST_STRIKE_DAMAGE, one, false);
        CardDamageTable firstStrike = new CardDamageTable();
        firstStrike.put(knight, bear, 2);
        combatDamage(game, firstStrike);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE, one, false);
        CardDamageTable regular = new CardDamageTable();
        if (bear.isInPlay()) regular.put(bear, knight, 2);
        regular.put(giant, two, 3);
        combatDamage(game, regular);
        int life = two.getLife();
        int creatures = two.getCreaturesInPlay().size();
        if (!knight.isInPlay()) throw new AssertionError("Fog did not protect the attacker");
        cast(one, "Shock", two);
        resolve(game);
        System.out.printf("TRACE moonshadow-fog|fog|%d|%d|%d%n", life, creatures, two.getLife());
    }

    private void unpreventable() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card giant = addCard("Hill Giant", one);
        addCards("Mountain", 2, one);
        addCard("Plains", two);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, one, false);
        cast(two, "Holy Day", null);
        cast(one, "Flaring Pain", null);
        resolve(game);
        CardDamageTable hits = new CardDamageTable();
        hits.put(giant, two, 3);
        combatDamage(game, hits);
        System.out.printf("TRACE moonshadow-fog|unpreventable|%d%n", two.getLife());
    }

    public static void main(String[] args) {
        try {
            MoonshadowFogTrace trace = new MoonshadowFogTrace();
            trace.initializeModel();
            trace.millBatch();
            trace.discard();
            trace.deaths(false);
            trace.deaths(true);
            trace.exile();
            trace.tokenAndDeparture();
            trace.ownership();
            trace.newVisit();
            trace.fog();
            trace.unpreventable();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
