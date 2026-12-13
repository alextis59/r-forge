package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityFactory;
import forge.game.ability.AbilityUtils;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class TreasureSpentTrace extends SimulationTest {
    private Game prepare(String land, int lands, int tokens) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        player.setTeam(1);
        game.getPlayers().get(0).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        addCardToZone("Island", player, ZoneType.Library);
        addCardToZone("Forest", player, ZoneType.Library);
        Card host = null;
        for (int i = 0; i < lands; i++) host = addCard(land, player);
        if (tokens > 0) {
            var create = AbilityFactory.getAbility("DB$ Token | TokenScript$ c_a_treasure_sac | TokenAmount$ " + tokens, host);
            create.setActivatingPlayer(player);
            AbilityUtils.resolve(create);
        }
        finish(game);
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

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static long treasures(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Treasure")).count();
    }

    private void cast(Game game, Player player, String name, Card target) {
        var spell = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, target == null ? null : sa -> {
            sa.resetTargets();
            sa.getTargets().add(target);
        })) throw new AssertionError("Could not pay to cast " + name);
        game.getStack().resolveStack();
        finish(game);
    }

    private static void floatTreasure(Player player, Card token, String color) {
        var mana = token.getSpellAbilities().stream().filter(SpellAbility::isManaAbility).findFirst().orElseThrow();
        mana.setActivatingPlayer(player);
        mana.getManaPart().setExpressChoice(color);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(mana, null)) {
            throw new AssertionError("Could not float Treasure mana");
        }
    }

    private void hexblade(boolean paid) {
        var game = prepare("Swamp", paid ? 1 : 2, paid ? 1 : 0);
        var player = game.getPlayers().get(1);
        if (paid) {
            var token = player.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(c -> c.isToken() && c.getType().hasSubtype("Treasure")).findFirst().orElseThrow();
            floatTreasure(player, token, "B");
        }
        cast(game, player, "Hired Hexblade", null);
        int triggers = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE treasure-spent|hexblade-%b|%d|%d|%d%n", paid, triggers,
                player.getCardsIn(ZoneType.Hand).size(), player.getLife());
        if (paid) {
            addCard("Plains", player);
            cast(game, player, "Cloudshift", find(player, "Hired Hexblade"));
            System.out.printf("TRACE treasure-spent|hexblade-blink|%d|%d|%d%n", game.getStack().size(),
                    player.getCardsIn(ZoneType.Hand).size(), player.getLife());
        }
    }

    private void sellSword(boolean paid) {
        var game = prepare("Mountain", paid ? 3 : 4, paid ? 1 : 0);
        var player = game.getPlayers().get(1);
        cast(game, player, "Jaded Sell-Sword", null);
        int triggers = game.getStack().size();
        resolve(game);
        var sword = find(player, "Jaded Sell-Sword");
        System.out.printf("TRACE treasure-spent|sell-sword-%b|%d|%b|%b%n", paid, triggers,
                sword.hasKeyword(Keyword.FIRST_STRIKE), sword.hasKeyword(Keyword.HASTE));
    }

    private void marut(int paid) {
        var game = prepare("Island", 8 - paid, paid);
        var player = game.getPlayers().get(1);
        cast(game, player, "Marut", null);
        int triggers = game.getStack().size();
        game.getAction().moveToGraveyard(find(player, "Marut"), null);
        resolve(game);
        System.out.printf("TRACE treasure-spent|marut-%d|%d|%d%n", paid, triggers, treasures(player));
    }

    private void price(boolean paid) {
        var game = prepare("Mountain", paid ? 2 : 3, paid ? 1 : 0);
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var giant = addCard("Hill Giant", opponent);
        giant.setTapped(true);
        finish(game);
        cast(game, player, "Price of Loyalty", giant);
        var borrowed = find(player, "Hill Giant");
        System.out.printf("TRACE treasure-spent|price-%b|%d|%d|%b|%b%n", paid, borrowed.getNetPower(), borrowed.getNetToughness(),
                borrowed.hasKeyword(Keyword.HASTE), borrowed.isTapped());
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP, () -> finish(game))) {
            throw new AssertionError("Could not reach cleanup");
        }
        resolve(game);
        var returned = find(opponent, "Hill Giant");
        if (returned.getNetPower() != 3 || returned.hasKeyword(Keyword.HASTE)) {
            throw new AssertionError("Price of Loyalty's effects outlived their duration");
        }
    }

    private static void activate(Player player, Card host, ApiType api, Card target) {
        var ability = host.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, target == null ? null : sa -> {
            sa.resetTargets();
            sa.getTargets().add(target);
        })) throw new AssertionError("Could not pay to activate " + host);
    }

    private void fixer(boolean paid) {
        var game = prepare("Mountain", 1, paid ? 1 : 0);
        var player = game.getPlayers().get(1);
        if (!paid) addCard("Forest", player);
        var fixer = addCard("Jetmir's Fixer", player);
        finish(game);
        activate(player, fixer, ApiType.Branch, null);
        resolve(game);
        if (fixer.getNetPower() != 3 || fixer.getNetToughness() != 3) {
            throw new AssertionError("The Fixer should be 3/3 after activation");
        }
        int counters = fixer.getCounters(CounterEnumType.P1P1);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP, () -> finish(game))) {
            throw new AssertionError("Could not reach cleanup");
        }
        resolve(game);
        System.out.printf("TRACE treasure-spent|fixer-%b|%d|%d%n", paid, counters, fixer.getNetPower());
    }

    private void paladin(boolean paid) {
        var game = prepare("Swamp", paid ? 4 : 3, 0);
        var player = game.getPlayers().get(1);
        var paladin = addCard("Forsworn Paladin", player);
        paladin.setSickness(false);
        var bear = addCard("Grizzly Bears", player);
        finish(game);
        if (paid) {
            activate(player, paladin, ApiType.Token, null);
            if (!paladin.isTapped() || player.getLife() != 19) {
                throw new AssertionError("Expected tap and life costs to be paid");
            }
            resolve(game);
            if (treasures(player) != 1) throw new AssertionError("Expected the Paladin's Treasure");
        }
        activate(player, paladin, ApiType.Pump, bear);
        resolve(game);
        if (treasures(player) != 0) throw new AssertionError("Expected the Treasure to pay for the pump");
        System.out.printf("TRACE treasure-spent|paladin-%b|%d|%b|%d%n", paid, bear.getNetPower(),
                bear.hasKeyword(Keyword.DEATHTOUCH), player.getLife());
    }

    public static void main(String[] args) {
        var trace = new TreasureSpentTrace();
        trace.initializeModel();
        for (boolean paid : new boolean[]{false, true}) {
            trace.hexblade(paid);
            trace.sellSword(paid);
            trace.marut(paid ? 2 : 0);
            trace.price(paid);
            trace.fixer(paid);
            trace.paladin(paid);
        }
    }
}
