package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.function.Consumer;

/** Compare paid mana abilities, the stack, and charge counters in the release engine. */
public final class ChargeManaTrace extends SimulationTest {
    private Game position(String... permanents) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1);
        for (String name : permanents) {
            addCard(name, player);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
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

    private Card land(Game game, String name) {
        Player player = game.getPlayers().get(1);
        Card host = player.playLand(addCardToZone(name, player, ZoneType.Hand), null);
        finish(game);
        return host;
    }

    private Card cast(Game game, String name) {
        Player player = game.getPlayers().get(1);
        Card spell = addCardToZone(name, player, ZoneType.Hand);
        activate(player, spell.getFirstSpellAbility());
        resolve(game);
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void activate(Player player, SpellAbility ability) {
        activate(player, ability, null);
    }

    private static void activate(Player player, SpellAbility ability, Consumer<SpellAbility> choice) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, choice)) {
            throw new AssertionError("Could not activate " + ability);
        }
        finish(player.getGame());
    }

    private static void mana(Card source, String output, String chosen) {
        Player player = source.getController();
        var ability = source.getManaAbilities().stream()
                .filter(a -> output.equals(a.getParam("Produced"))).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (chosen != null) {
            ability.getManaPart().setExpressChoice(chosen);
        }
        if (!ComputerUtil.playNoStack(player, ability, player.getGame(), false)) {
            throw new AssertionError("Could not produce mana from " + source.getName());
        }
        finish(player.getGame());
    }

    private static void ready(Card source) {
        source.setTapped(false);
        source.getController().getManaPool().clearPool(false);
    }

    private static void trace(Card source, String step) {
        var pool = source.getController().getManaPool();
        System.out.printf("TRACE charge-mana|%s|%s|%b|%d|%d/%d/%d/%d/%d/%d|%d|%d%n",
                source.getName(), step, source.isTapped(), source.getCounters(CounterEnumType.CHARGE),
                pool.getAmountOfColor((byte) 1), pool.getAmountOfColor((byte) 2),
                pool.getAmountOfColor((byte) 4), pool.getAmountOfColor((byte) 8),
                pool.getAmountOfColor((byte) 16), pool.getAmountOfColor((byte) 32),
                source.getGame().getStack().size(), source.getCounters(CounterEnumType.P1P1));
    }

    private void vivid(String name, String printed) {
        Card source = land(position(), name);
        trace(source, "entry");
        ready(source);
        mana(source, printed, null);
        trace(source, "printed mana");
        String other = printed.equals("U") ? "R" : "U";
        for (int remaining : new int[]{1, 0}) {
            ready(source);
            mana(source, "Any", other);
            trace(source, "charge leaves " + remaining);
        }
        ready(source);
        mana(source, printed, null);
        trace(source, "depleted printed mana");
    }

    private static void traceCounterLand(Player player, String name, CounterEnumType kind, String step) {
        var source = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElse(null);
        if (source == null && player.getCardsIn(ZoneType.Graveyard).stream()
                .noneMatch(c -> c.getName().equals(name))) {
            throw new AssertionError("Missing land: " + name);
        }
        var pool = player.getManaPool();
        System.out.printf("TRACE charge-mana|%s|%s|%s|%b|%d|%d/%d/%d/%d/%d/%d|%d%n",
                name, step, source == null ? "graveyard" : "battlefield",
                source != null && source.isTapped(), source == null ? 0 : source.getCounters(kind),
                pool.getAmountOfColor((byte) 1), pool.getAmountOfColor((byte) 2),
                pool.getAmountOfColor((byte) 4), pool.getAmountOfColor((byte) 8),
                pool.getAmountOfColor((byte) 16), pool.getAmountOfColor((byte) 32),
                player.getGame().getStack().size());
    }

    private void depletion(String name, String color) {
        Card source = land(position(), name);
        Player player = source.getController();
        traceCounterLand(player, name, CounterEnumType.DEPLETION, "entry");
        ready(source);
        mana(source, color, null);
        traceCounterLand(player, name, CounterEnumType.DEPLETION, "first activation");
        ready(source);
        mana(source, color, null);
        traceCounterLand(player, name, CounterEnumType.DEPLETION, "last activation");
    }

    private void mining() {
        String name = "Gemstone Mine";
        Game game = position();
        Card source = land(game, name);
        Player player = source.getController();
        traceCounterLand(player, name, CounterEnumType.MINING, "entry");
        mana(source, "Any", "W");
        traceCounterLand(player, name, CounterEnumType.MINING, "first activation");
        ready(source);
        mana(source, "Any", "U");
        traceCounterLand(player, name, CounterEnumType.MINING, "second activation");
        ready(source);
        activate(player, addCardToZone("Lightning Bolt", player, ZoneType.Hand).getFirstSpellAbility(),
                ability -> ability.getTargets().add(game.getPlayers().get(0)));
        traceCounterLand(player, name, CounterEnumType.MINING, "last counter pays for Lightning Bolt");
    }

    private void proliferateManaCounters() {
        Game game = position("Karn's Bastion", "Island", "Island", "Island", "Island");
        Player player = game.getPlayers().get(1);
        land(game, "Gemstone Mine");
        player.setLandsPlayedThisTurn(0);
        land(game, "Saprazzan Skerry");
        Card bastion = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Karn's Bastion")).findFirst().orElseThrow();
        var ability = bastion.getSpellAbilities().stream()
                .filter(a -> a.getApi() == ApiType.Proliferate).findFirst().orElseThrow();
        activate(player, ability);
        resolve(game);
        traceCounterLand(player, "Gemstone Mine", CounterEnumType.MINING, "proliferated");
        traceCounterLand(player, "Saprazzan Skerry", CounterEnumType.DEPLETION, "proliferated");
    }

    private void run() {
        vivid("Vivid Meadow", "W");
        vivid("Vivid Creek", "U");
        vivid("Vivid Marsh", "B");
        vivid("Vivid Crag", "R");
        vivid("Vivid Grove", "G");

        Card bridge = land(position(), "Tendo Ice Bridge");
        trace(bridge, "entry");
        mana(bridge, "Any", "U");
        trace(bridge, "charge payment");

        Game charging = position();
        Card core = land(charging, "Mirrodin's Core");
        var ability = core.getSpellAbilities().stream()
                .filter(a -> a.getApi() == ApiType.PutCounter).findFirst().orElseThrow();
        activate(core.getController(), ability);
        trace(core, "charging on stack");
        resolve(charging);
        trace(core, "charged");
        ready(core);
        mana(core, "Any", "U");
        trace(core, "charge payment");

        Card sphere = cast(position("Island", "Island"), "Sphere of the Suns");
        trace(sphere, "entry");
        ready(sphere);
        mana(sphere, "Any", "U");
        trace(sphere, "charge payment");

        Game storing = position("Gemstone Array", "Island", "Island");
        Card array = storing.getPlayers().get(1).getCardsIn(ZoneType.Battlefield).get(0);
        var store = array.getSpellAbilities().stream()
                .filter(a -> a.getApi() == ApiType.PutCounter).findFirst().orElseThrow();
        activate(array.getController(), store);
        trace(array, "charging on stack");
        resolve(storing);
        trace(array, "charged");
        mana(array, "Any", "U");
        trace(array, "charge payment");

        Card prism = cast(position("Island", "Plains"), "Pentad Prism");
        trace(prism, "two colors spent");
        mana(prism, "Any", "W");
        mana(prism, "Any", "G");
        trace(prism, "two charge activations");

        trace(cast(position("Plains", "Plains", "Island"), "Suntouched Myr"), "creature sunburst");
        trace(cast(position("Plains", "Island", "Swamp", "Mountain", "Forest"), "Skyreach Manta"),
                "creature sunburst");

        trace(land(position("Doubling Season"), "Vivid Grove"), "doubled entry");
        Card mountain = land(position("Blood Moon"), "Vivid Grove");
        trace(mountain, "blood moon entry");
        mana(mountain, "R", null);
        trace(mountain, "blood moon mana");

        depletion("Remote Farm", "W");
        depletion("Saprazzan Skerry", "U");
        depletion("Peat Bog", "B");
        depletion("Sandstone Needle", "R");
        depletion("Hickory Woodlot", "G");
        mining();
        proliferateManaCounters();
    }

    public static void main(String[] args) {
        try {
            var trace = new ChargeManaTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
