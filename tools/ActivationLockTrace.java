package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.function.Predicate;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public final class ActivationLockTrace extends SimulationTest {
    private record Case(String label, String wall, String mana, String spell) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private Game fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
        actor.setTeam(1);
        other.setTeam(0);
        actor.setLife(20, null);
        other.setLife(20, null);
        for (Player player : List.of(actor, other)) {
            for (int i = 0; i < 4; i++) addCardToZone("Forest", player, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        return game;
    }

    private Card enter(Player player, String name) {
        Card host = player.getGame().getAction().moveToPlay(
                addCardToZone(name, player, ZoneType.Hand), player, null, AbilityKey.newMap());
        host.setSickness(false);
        finish(player.getGame());
        return host;
    }

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static boolean canPlay(Card card, Player player, Predicate<SpellAbility> kind, Card target) {
        SpellAbility ability = card.getSpellAbilities().stream().filter(kind).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (target != null) {
            ability.resetTargets();
            ability.getTargets().add(target);
        }
        return ability.canPlay() && ability.checkRestrictions(player);
    }

    private static void availability(String stage, Player actor, Player other) {
        Predicate<SpellAbility> mana = SpellAbility::isManaAbility;
        String facts = Stream.of(
                canPlay(find(actor, "Sol Ring"), actor, mana, null),
                canPlay(find(actor, "Darksteel Citadel"), actor, mana, null),
                canPlay(find(actor, "Llanowar Elves"), actor, mana, null),
                canPlay(find(actor, "Vulshok Morningstar"), actor,
                        ability -> ability.getApi() == ApiType.Attach, find(actor, "Grizzly Bears")),
                canPlay(find(actor, "Chromatic Star"), actor, mana, null),
                canPlay(find(actor, "Karn, Scion of Urza"), actor, ability -> ability.getApi() == ApiType.Token, null),
                canPlay(find(other, "Llanowar Elves"), other, mana, null))
                .map(String::valueOf).collect(Collectors.joining(","));
        System.out.printf("TRACE activation-lock|%s|%s%n", stage, facts);
    }

    private void runRestrictions() {
        for (String name : List.of("Null Rod", "Collector Ouphe", "Stony Silence", "Cursed Totem",
                "Damping Matrix", "Linvala, Keeper of Silence", "Clarion Conqueror", "The Immortal Sun")) {
            Game game = fixture();
            Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
            for (String resident : List.of("Forest", "Forest", "Sol Ring", "Darksteel Citadel",
                    "Llanowar Elves", "Vulshok Morningstar", "Grizzly Bears", "Chromatic Star")) {
                addCard(resident, actor).setSickness(false);
            }
            enter(actor, "Karn, Scion of Urza");
            addCard("Llanowar Elves", other).setSickness(false);
            Card lock = enter(other, name);
            availability(name, actor, other);
            game.getAction().moveToHand(lock, null);
            finish(game);
            availability(name + "-removed", actor, other);
        }
    }

    private void runScope() {
        Game game = fixture();
        Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
        addCard("Plains", actor);
        Card own = addCard("Llanowar Elves", actor);
        Card enchanted = addCard("Llanowar Elves", other);
        own.setSickness(false);
        enchanted.setSickness(false);
        SpellAbility aura = addCardToZone("Demotion", actor, ZoneType.Hand).getFirstSpellAbility();
        aura.setActivatingPlayer(actor);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(aura, action -> action.getTargets().add(enchanted))) {
            throw new AssertionError("Could not cast Demotion");
        }
        game.getStack().resolveStack();
        finish(game);
        Predicate<SpellAbility> mana = SpellAbility::isManaAbility;
        System.out.printf("TRACE activation-lock|aura|%s,%s%n", canPlay(own, actor, mana, null),
                canPlay(enchanted, other, mana, null));
        game.getAction().moveToHand(find(actor, "Demotion"), null);
        finish(game);
        System.out.printf("TRACE activation-lock|aura-removed|%s%n", canPlay(enchanted, other, mana, null));

        Game turnGame = fixture();
        Player controller = turnGame.getPlayers().get(1), opponent = turnGame.getPlayers().get(0);
        Card ring = addCard("Sol Ring", opponent);
        enter(controller, "Grand Abolisher");
        System.out.printf("TRACE activation-lock|abolisher-turn|%s%n", canPlay(ring, opponent, mana, null));
        turnGame.getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent);
        finish(turnGame);
        System.out.printf("TRACE activation-lock|abolisher-opponent-turn|%s%n", canPlay(ring, opponent, mana, null));
    }

    private static void checkpoint(Game game, Case scenario, String phase, Player caster) {
        long board = caster.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(scenario.spell())).count();
        long graveyard = caster.getCardsIn(ZoneType.Graveyard).stream()
                .filter(card -> card.getName().equals(scenario.spell())).count();
        long tapped = caster.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
        System.out.printf("TRACE activation-lock|%s|%s|%d|%d|%d|%d|%d%n",
                scenario.label(), phase, game.getStack().size(), caster.getLife(), board, graveyard, tapped);
    }

    private void runCounters() {
        for (Case scenario : List.of(
                new Case("bauble-zero", "Vexing Bauble", "", "Ornithopter"),
                new Case("bauble-colorless", "Vexing Bauble", "Wastes", "Sol Ring"),
                new Case("bauble-colored", "Vexing Bauble", "Forest", "Sol Ring"),
                new Case("bauble-phyrexian", "Vexing Bauble", "Grizzly Bears", "Mutagenic Growth"),
                new Case("bauble-convoke", "Vexing Bauble", "Grizzly Bears", "Gather Courage"),
                new Case("bauble-removed", "Vexing Bauble", "", "Ornithopter"),
                new Case("mirror-colorless", "Void Mirror", "Wastes", "Sol Ring"),
                new Case("mirror-colored", "Void Mirror", "Forest", "Sol Ring"))) {
            Game game = fixture();
            Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
            if (!scenario.mana().isEmpty()) addCard(scenario.mana(), actor).setSickness(false);
            if (scenario.label().equals("bauble-convoke")) enter(other, "Cursed Totem");
            Card wall = enter(other, scenario.wall());
            SpellAbility spell = addCardToZone(scenario.spell(), actor, ZoneType.Hand).getFirstSpellAbility();
            spell.setActivatingPlayer(actor);
            GameEntity target = switch (scenario.spell()) {
                case "Mutagenic Growth", "Gather Courage" -> find(actor, scenario.mana());
                default -> null;
            };
            if (!((PlayerControllerAi) actor.getController()).playWithRollback(spell, action -> {
                if (target != null) action.getTargets().add(target);
            })) {
                throw new AssertionError("Could not cast " + scenario);
            }
            finish(game);
            checkpoint(game, scenario, "announced", actor);
            if (scenario.label().equals("bauble-removed")) {
                game.getAction().moveToHand(wall, null);
                finish(game);
            }
            while (!game.getStack().isEmpty()) {
                game.getStack().resolveStack();
                finish(game);
            }
            checkpoint(game, scenario, "resolved", actor);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new ActivationLockTrace();
            trace.initializeModel();
            trace.runRestrictions();
            trace.runScope();
            trace.runCounters();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
