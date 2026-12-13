package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.ai.ComputerUtilMana;
import forge.card.ICardFace;
import forge.game.Game;
import forge.game.GameAction;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.cost.Cost;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.staticability.StaticAbilityCantBeCast;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.Predicate;

public final class InitiativeRulesTrace extends SimulationTest {
    private static final String ARCHON = "Archon of Emeria";
    private static final String CHANCELLOR = "Chancellor of the Annex";
    private static final String PEACEKEEPER = "Anointed Peacekeeper";

    private Game fixture() {
        Game game = initAndCreateGame();
        actor(game).setTeam(1);
        opponent(game).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor(game));
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void choose(Player player, boolean reveal, boolean pay) {
        Game game = player.getGame();
        var controller = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public List<SpellAbility> chooseSaToActivateFromOpeningHand(List<SpellAbility> options) {
                return reveal ? options : List.of();
            }
            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility ability, boolean alreadyPaid,
                    FCollectionView<Player> allPayers) {
                return pay && super.payCostToPreventEffect(cost, ability, alreadyPaid, allPayers);
            }
        };
        player.addController(game.getNextTimestamp(), player, controller, false);
    }

    private static void opening(Game game) throws ReflectiveOperationException {
        var method = GameAction.class.getDeclaredMethod("runOpeningHandActions", Player.class);
        method.setAccessible(true);
        method.invoke(game.getAction(), actor(game));
        finish(game);
    }

    private int cast(Player player, String name, Consumer<SpellAbility> action) {
        SpellAbility spell = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        if (!play(player, spell, action)) {
            throw new AssertionError("Could not cast " + name);
        }
        return spell.getHostCard().getId();
    }

    private static boolean play(Player player, SpellAbility ability, Consumer<SpellAbility> action) {
        ability.setActivatingPlayer(player);
        boolean played = ((PlayerControllerAi) player.getController()).playWithRollback(ability, action);
        finish(player.getGame());
        return played;
    }

    private static void chooseName(Player player, String name) {
        Game game = player.getGame();
        var controller = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public String chooseCardName(SpellAbility spell, Predicate<ICardFace> validFace, String valid, String prompt) {
                return name;
            }
        };
        player.addController(game.getNextTimestamp(), player, controller, false);
    }

    private static void trace(Game game, String scenario, String step, int id) {
        Card found = game.findById(id);
        String zone = found == null ? "-" : found.getZone().getZoneType().name();
        long chancellors = actor(game).getCardsIn(ZoneType.Hand).stream()
                .filter(card -> card.getName().equals(CHANCELLOR)).count();
        long tapped = opponent(game).getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isLand() && card.isTapped()).count();
        System.out.printf("TRACE initiative-rules|%s|%s|%d|%d|%d|%d|%s%n",
                scenario, step, game.getStack().size(), chancellors,
                opponent(game).getCardsIn(ZoneType.Command).size(), tapped, zone);
    }

    private void archon() {
        for (String scenario : List.of("opponent-nonbasic", "opponent-basic", "own-nonbasic", "removed")) {
            Game game = fixture();
            Player caster = actor(game), other = opponent(game);
            Player host = scenario.equals("own-nonbasic") ? caster : other;
            Card archon = addCard(ARCHON, host);
            finish(game);
            if (scenario.equals("removed")) {
                addCards("Swamp", 3, caster);
                cast(caster, "Murder", ability -> ability.getTargets().add(archon));
                resolve(game);
            } else {
                cast(caster, "Memnite", ability -> {});
                resolve(game);
            }
            Card land = addCardToZone(scenario.equals("opponent-basic") ? "Snow-Covered Plains" : "Wasteland",
                    caster, ZoneType.Hand);
            SpellAbility play = land.getSpellAbilities().stream().filter(SpellAbility::isLandAbility).findFirst().orElseThrow();
            play.setActivatingPlayer(caster);
            play.resolve();
            finish(game);
            Card played = game.findById(land.getId());
            Card creature = addCardToZone("Ornithopter", caster, ZoneType.Hand);
            SpellAbility attempt = creature.getFirstSpellAbility();
            attempt.setActivatingPlayer(caster);
            boolean limited = StaticAbilityCantBeCast.cantBeCastAbility(attempt, creature, caster);
            System.out.printf("TRACE initiative-rules|%s|archon|%b|%b%n", scenario, played.isTapped(), limited);
        }
    }

    private void chancellor() throws ReflectiveOperationException {
        for (String scenario : List.of("declined", "unpaid", "paid", "refused", "two-paid", "stifled", "battlefield", "leaves")) {
            Game game = fixture();
            Player owner = actor(game), caster = opponent(game);
            choose(owner, !scenario.equals("declined"), true);
            choose(caster, false, !scenario.equals("refused"));
            if (scenario.equals("battlefield") || scenario.equals("leaves")) {
                addCard(CHANCELLOR, owner);
            } else {
                int count = scenario.equals("two-paid") ? 2 : 1;
                for (int i = 0; i < count; i++) addCardToZone(CHANCELLOR, owner, ZoneType.Hand);
                opening(game);
            }
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            switch (scenario) {
                case "paid", "refused" -> addCard("Island", caster);
                case "two-paid" -> addCards("Island", 2, caster);
                default -> { }
            }
            trace(game, scenario, "before", -1);
            int id = cast(caster, "Memnite", ability -> {});
            trace(game, scenario, "first-spell", id);
            if (scenario.equals("stifled")) {
                addCard("Island", owner);
                SpellAbility trigger = game.getStack().peekAbility();
                cast(owner, "Stifle", ability -> ability.getTargets().add(trigger));
                resolve(game);
            } else if (scenario.equals("leaves")) {
                Card chancellor = owner.getCardsIn(ZoneType.Battlefield).getFirst();
                addCards("Swamp", 3, owner);
                cast(owner, "Murder", ability -> ability.getTargets().add(chancellor));
                resolve(game);
            }
            while (!game.getStack().isEmpty()) resolve(game);
            trace(game, scenario, "first-result", id);
            int second = cast(caster, "Ornithopter", ability -> {});
            trace(game, scenario, "second-spell", second);
            while (!game.getStack().isEmpty()) resolve(game);
            trace(game, scenario, "second-result", second);
        }
    }

    private Game peacekeeper(String name, int copies) {
        Game game = fixture();
        Player player = actor(game);
        chooseName(player, name);
        addCards("Plains", 3 * copies, player);
        for (int i = 0; i < copies; i++) {
            int card = cast(player, PEACEKEEPER, ability -> {});
            resolve(game);
            if (!game.findById(card).getNamedCard().equals(name)) {
                throw new AssertionError("Peacekeeper did not name " + name);
            }
        }
        return game;
    }

    private static long tappedLands(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream().filter(card -> card.isLand() && card.isTapped()).count();
    }

    private void peacekeeperSpells() {
        for (String scenario : List.of("named-low", "named-paid", "other-spell", "own-spell", "stacked-low", "stacked-paid", "removed")) {
            int copies = scenario.startsWith("stacked") ? 2 : 1;
            Game game = peacekeeper("Lightning Bolt", copies);
            Player caster = scenario.equals("own-spell") ? actor(game) : opponent(game);
            Player target = caster == actor(game) ? opponent(game) : actor(game);
            int mana = switch (scenario) {
                case "named-paid", "stacked-low" -> 3;
                case "stacked-paid" -> 5;
                default -> 1;
            };
            addCards("Mountain", mana, caster);
            if (scenario.equals("removed")) {
                addCards("Swamp", 3, target);
                Card keeper = target.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(card -> card.getName().equals(PEACEKEEPER)).findFirst().orElseThrow();
                cast(target, "Murder", ability -> ability.getTargets().add(keeper));
                resolve(game);
            }
            long before = tappedLands(caster);
            String name = scenario.equals("other-spell") ? "Shock" : "Lightning Bolt";
            boolean played = play(caster, addCardToZone(name, caster, ZoneType.Hand).getFirstSpellAbility(),
                    ability -> ability.getTargets().add(target));
            if (played) resolve(game);
            System.out.printf("TRACE peacekeeper|%s|%b|%d|%d%n", scenario, played, tappedLands(caster) - before, target.getLife());
        }
    }

    private void peacekeeperAbilities() {
        for (String scenario : List.of("wasteland-low", "wasteland-paid", "wasteland-own", "ballista-low", "ballista-paid",
                "cycling-low", "cycling-paid", "loyalty-low", "loyalty-paid", "mana-filter")) {
            String name = scenario.startsWith("wasteland") ? "Wasteland" : scenario.startsWith("ballista") ? "Walking Ballista"
                    : scenario.startsWith("cycling") ? "Street Wraith" : scenario.startsWith("loyalty") ? "Karn, Scion of Urza" : "Darkwater Catacombs";
            Game game = peacekeeper(name, 1);
            Player caster = scenario.equals("wasteland-own") ? actor(game) : opponent(game);
            Player target = caster == actor(game) ? opponent(game) : actor(game);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            int mana = scenario.endsWith("paid") || scenario.endsWith("own") ? 2 : 1;
            addCards("Island", mana, caster);
            boolean cycling = name.equals("Street Wraith");
            Card host = cycling ? addCardToZone(name, caster, ZoneType.Hand) : addCard(name, caster);
            Card tomb = scenario.startsWith("wasteland") ? addCard("Ancient Tomb", target) : null;
            if (name.equals("Walking Ballista")) {
                host.addCounterInternal(CounterEnumType.P1P1, 2, caster, false, null, null);
            }
            if (name.equals("Karn, Scion of Urza")) {
                host.addCounterInternal(CounterEnumType.LOYALTY, 5, caster, false, null, null);
            }
            if (cycling) addCardToZone("Forest", caster, ZoneType.Library);
            finish(game);
            boolean played;
            long detail;
            long before = tappedLands(caster);
            if (scenario.equals("mana-filter")) {
                SpellAbility manaAbility = host.getManaAbilities().iterator().next();
                played = play(caster, manaAbility, ability -> {});
                detail = caster.getManaPool().totalMana();
            } else {
                SpellAbility ability = host.getSpellAbilities().stream().filter(spell -> {
                    if (scenario.startsWith("wasteland")) return !spell.isSpell() && spell.getApi() == ApiType.Destroy;
                    if (scenario.startsWith("ballista")) return !spell.isSpell() && spell.getApi() == ApiType.DealDamage;
                    if (cycling) return spell.isCycling();
                    return spell.isPwAbility();
                }).findFirst().orElseThrow();
                ability.setActivatingPlayer(caster);
                played = ComputerUtilMana.canPayManaCost(ability, caster, 0, false) && play(caster, ability, spell -> {
                    if (tomb != null) spell.getTargets().add(tomb);
                    if (scenario.startsWith("ballista")) spell.getTargets().add(target);
                });
                if (played && !scenario.startsWith("loyalty")) resolve(game);
                detail = scenario.startsWith("wasteland") ? (game.findById(tomb.getId()).isInPlay() ? 1 : 0)
                        : scenario.startsWith("loyalty") ? host.getCounters(CounterEnumType.LOYALTY)
                        : cycling ? caster.getLife() : target.getLife();
            }
            System.out.printf("TRACE peacekeeper|%s|%b|%d|%d%n", scenario, played, tappedLands(caster) - before, detail);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new InitiativeRulesTrace();
            trace.initializeModel();
            if (args.length > 0 && args[0].equals("peacekeeper")) {
                trace.peacekeeperSpells();
                trace.peacekeeperAbilities();
            } else {
                trace.archon();
                trace.chancellor();
            }
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
