package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.card.CardType;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameObject;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CardCopyService;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.DelayedReveal;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.Collection;
import java.util.List;
import java.util.Map;
import java.util.Set;
import forge.util.ITriggerEvent;
import forge.util.collect.FCollectionView;
import org.apache.commons.lang3.tuple.ImmutablePair;

public final class PhaseTriggerTrace extends SimulationTest {
    private Game fixture(String... names) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        player.setTeam(1);
        other.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        for (String name : names) {
            addCard(name, player);
        }
        for (Player p : List.of(player, other)) {
            addCardToZone("Plains", p, ZoneType.Library);
            addCardToZone("Mountain", p, ZoneType.Library);
        }
        return game;
    }

    private static void trace(Game game, String scenario, String step) {
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        var countered = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getCounters(CounterEnumType.P1P1) != 0)
                .map(card -> card.getName() + "=" + card.getCounters(CounterEnumType.P1P1))
                .sorted().toList();
        var hand = player.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
        var library = player.getCardsIn(ZoneType.Library);
        System.out.printf("TRACE phase-trigger|%s|%s|%d|%d|%d|%s|%s|%s%n",
                scenario, step, game.getStack().size(), player.getLife(), other.getLife(),
                String.join(",", countered), String.join(",", hand),
                library.isEmpty() ? "-" : library.getFirst().getName());
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void begin(Game game, PhaseType phase) {
        Player player = game.getPlayers().get(1);
        game.getPhaseHandler().devModeSet(phase, player);
        game.getAction().checkStateEffects(true);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(player), false);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void productionTrace(Game game, Player player, String scenario, String step) {
        var battlefield = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> !card.isPhasedOut()).toList();
        long artifacts = battlefield.stream().filter(Card::isArtifact).count();
        var tokens = battlefield.stream().filter(Card::isToken).map(Card::getName).sorted().toList();
        boolean aura = battlefield.stream().anyMatch(card -> card.getName().equals("Mechanized Production"));
        System.out.printf("TRACE phase-trigger|mechanized-%s|%s|%d|%d|%s|%b|%b%n",
                scenario, step, game.getStack().size(), artifacts, String.join(",", tokens), aura,
                player.hasWon());
    }

    private static void cast(Game game, Player player, Card card, Card target) {
        SpellAbility spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell,
                a -> { if (target != null) a.getTargets().add(target); })) {
            throw new AssertionError("Could not cast " + card.getName());
        }
        finish(game);
    }

    private void mechanizedProduction() {
        for (String scenario : List.of("basic", "seven", "doubled", "mixed", "other-name", "opponent-name",
                "aura-left", "host-left", "host-left-win", "both-left", "host-phased")) {
            Game game = fixture("Island", "Island", "Island", "Island");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            Card artifact = addCard("Sol Ring", player);
            switch (scenario) {
                case "seven" -> addCards("Sol Ring", 6, player);
                case "doubled" -> {
                    addCards("Sol Ring", 5, player);
                    addCard("Anointed Procession", player);
                }
                case "mixed" -> {
                    addCards("Memnite", 4, player);
                    addCards("Ornithopter", 3, player);
                }
                case "other-name", "host-left-win" -> addCards("Memnite", 8, player);
                case "opponent-name" -> addCards("Memnite", 8, other);
                case "both-left" -> addCards("Forest", 5, other);
                default -> { }
            }
            Card aura = addCardToZone("Mechanized Production", player, ZoneType.Hand);
            finish(game);
            cast(game, player, aura, artifact);
            resolve(game);
            begin(game, PhaseType.UPKEEP);
            productionTrace(game, player, scenario, "announced");
            switch (scenario) {
                case "aura-left" -> game.getAction().moveToHand(game.findById(aura.getId()), null);
                case "host-left", "host-left-win" -> game.getAction().moveToHand(artifact, null);
                case "both-left" -> cast(game, other,
                        addCardToZone("Fracturing Gust", other, ZoneType.Hand), null);
                case "host-phased" -> artifact.phase(false);
                default -> { }
            }
            finish(game);
            resolve(game);
            productionTrace(game, player, scenario, "resolved");
            if (scenario.equals("basic")) {
                begin(game, PhaseType.END_OF_TURN);
                resolve(game);
                productionTrace(game, player, scenario, "end");
            }
        }
    }

    private static void vaultTrace(Game game, String scenario, String step) {
        Player player = game.getPlayers().get(1);
        String tapped = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals("Mana Vault") && !card.isPhasedOut())
                .map(card -> Boolean.toString(card.isTapped())).findFirst().orElse("-");
        long tappedLands = player.getLandsInPlay().stream().filter(Card::isTapped).count();
        System.out.printf("TRACE phase-trigger|mana-vault-%s|%s|%d|%d|%s|%d%n",
                scenario, step, game.getStack().size(), player.getLife(), tapped, tappedLands);
    }

    private void manaVault() {
        for (String scenario : List.of("pay", "decline", "unaffordable", "untapped",
                "leave-upkeep", "leave-draw", "phase-draw", "untap-draw", "stun")) {
            Game game = fixture("Mana Vault", "Voltaic Key");
            Player player = game.getPlayers().get(1);
            addCards("Wastes", scenario.equals("unaffordable") ? 3 : 4, player);
            Card vault = player.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(card -> card.getName().equals("Mana Vault")).findFirst().orElseThrow();
            vault.setTapped(!scenario.equals("untapped"));
            if (scenario.equals("stun")) vault.setCounters(CounterEnumType.STUN, 1);
            if (List.of("decline", "leave-draw", "phase-draw", "untap-draw").contains(scenario)) {
                player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
                    @Override
                    public boolean confirmTrigger(WrappedAbility ability) {
                        return ability.isMandatory() || !ability.getHostCard().getName().equals("Mana Vault")
                                && super.confirmTrigger(ability);
                    }
                });
            }
            begin(game, PhaseType.UPKEEP);
            vaultTrace(game, scenario, "upkeep");
            if (scenario.equals("leave-upkeep")) game.getAction().moveToHand(vault, null);
            resolve(game);
            vaultTrace(game, scenario, "settled");
            begin(game, PhaseType.DRAW);
            vaultTrace(game, scenario, "draw");
            if (scenario.equals("leave-draw")) game.getAction().moveToHand(vault, null);
            if (scenario.equals("phase-draw")) vault.phase(false);
            if (scenario.equals("untap-draw")) {
                Card key = player.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(card -> card.getName().equals("Voltaic Key")).findFirst().orElseThrow();
                SpellAbility untap = key.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Untap)
                        .findFirst().orElseThrow();
                untap.setActivatingPlayer(player);
                if (!((PlayerControllerAi) player.getController()).playWithRollback(untap, a -> a.getTargets().add(vault))) {
                    throw new AssertionError("Could not activate Voltaic Key");
                }
            }
            resolve(game);
            vaultTrace(game, scenario, "finished");
        }
    }

    private void upkeep() {
        for (boolean remove : List.of(false, true)) {
            String name = remove ? "scute-land-lost" : "scute-land-held";
            Game game = fixture("Scute Mob", "Forest", "Island", "Mountain", "Plains", "Swamp");
            Player player = game.getPlayers().get(1);
            begin(game, PhaseType.UPKEEP);
            trace(game, name, "announced");
            if (remove) {
                Card land = player.getLandsInPlay().stream()
                        .filter(card -> card.getName().equals("Forest")).findFirst().orElseThrow();
                game.getAction().moveToHand(land, null);
            }
            resolve(game);
            trace(game, name, "resolved");
        }
        for (boolean remove : List.of(false, true)) {
            String name = remove ? "upkeep-chain-source-lost" : "upkeep-chain";
            Game game = fixture("Fretwork Colony", "Drana's Emissary", "Celestial Force");
            begin(game, PhaseType.UPKEEP);
            trace(game, name, "announced");
            if (remove) {
                Card colony = game.getPlayers().get(1).getCreaturesInPlay().stream()
                        .filter(card -> card.getName().equals("Fretwork Colony")).findFirst().orElseThrow();
                game.getAction().moveToGraveyard(colony, null);
            }
            resolve(game);
            trace(game, name, "resolved");
        }
    }

    private void combat() {
        Game game = fixture("Nessian Hornbeetle", "Rumbling Baloth");
        begin(game, PhaseType.COMBAT_BEGIN);
        trace(game, "combat", "announced");
        resolve(game);
        trace(game, "combat", "resolved");
    }

    private void endStep() {
        for (String mode : List.of("artifact-graveyard", "creature-graveyard", "creature-exile")) {
            Game game = fixture("Bulette", "Ichor Shade", "Archwing Dragon");
            Card departed = addCard(mode.startsWith("artifact") ? "Sol Ring" : "Grizzly Bears",
                    game.getPlayers().get(0));
            if (mode.endsWith("exile")) {
                game.getAction().exile(departed, null, AbilityKey.newMap());
            } else {
                game.getAction().moveToGraveyard(departed, null);
            }
            begin(game, PhaseType.END_OF_TURN);
            trace(game, mode, "announced");
            resolve(game);
            trace(game, mode, "resolved");
        }
        Game game = fixture("Savage Gorger");
        Player other = game.getPlayers().get(0);
        other.loseLife(1, false, false, null);
        other.gainLife(1, null, null);
        begin(game, PhaseType.END_OF_TURN);
        trace(game, "life-history", "announced");
        resolve(game);
        trace(game, "life-history", "resolved");
    }

    private void choices() {
        Game optional = fixture("Rushwood Elemental");
        Player chooser = optional.getPlayers().get(1);
        chooser.dangerouslySetController(new PlayerControllerAi(optional, chooser, chooser.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return !ability.getHostCard().getName().equals("Rushwood Elemental")
                        && super.confirmTrigger(ability);
            }
        });
        begin(optional, PhaseType.UPKEEP);
        trace(optional, "optional", "announced");
        resolve(optional);
        trace(optional, "optional", "declined");

        Game scry = fixture("Geist of the Archives");
        Player player = scry.getPlayers().get(1);
        player.dangerouslySetController(new PlayerControllerAi(scry, player, player.getLobbyPlayer()) {
            @Override
            public ImmutablePair<CardCollection, CardCollection> arrangeForScry(CardCollection top) {
                return ImmutablePair.of(new CardCollection(), top);
            }
        });
        begin(scry, PhaseType.UPKEEP);
        trace(scry, "scry", "announced");
        resolve(scry);
        trace(scry, "scry", "resolved");
    }

    private static Card onBoard(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private void amounts() {
        for (boolean remove : List.of(false, true)) {
            String name = remove ? "muse-zombie-left" : "muse-two-zombies";
            Game game = fixture("Graveborn Muse", "Walking Corpse");
            Player player = game.getPlayers().get(1);
            begin(game, PhaseType.UPKEEP);
            trace(game, name, "announced");
            if (remove) game.getAction().moveToHand(onBoard(player, "Walking Corpse"), null);
            resolve(game);
            trace(game, name, "resolved");
        }
        for (boolean remove : List.of(false, true)) {
            String name = remove ? "furnace-land-left" : "furnace-two-basics";
            Game game = fixture("Plains", "Island");
            Player player = game.getPlayers().get(1);
            addCard("Furnace Punisher", game.getPlayers().get(0));
            begin(game, PhaseType.UPKEEP);
            trace(game, name, "announced");
            if (remove) game.getAction().moveToHand(onBoard(player, "Island"), null);
            resolve(game);
            trace(game, name, "resolved");
        }
        for (boolean frozen : List.of(false, true)) {
            String name = frozen ? "drain-life-frozen" : "drain-life-lost";
            Game game = fixture("Agent of Masks");
            if (frozen) addCard("Platinum Emperion", game.getPlayers().get(0));
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            trace(game, name, "resolved");
        }
        for (boolean equalize : List.of(false, true)) {
            String name = equalize ? "enforcer-life-equalized" : "enforcer-life-ahead";
            Game game = fixture("Glorious Enforcer");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            player.gainLife(3, null, null);
            begin(game, PhaseType.COMBAT_BEGIN);
            if (game.getStack().size() != 1) throw new AssertionError("Expected the trigger");
            if (equalize) other.gainLife(3, null, null);
            resolve(game);
            System.out.printf("TRACE phase-trigger|%s|%b%n", name,
                    onBoard(player, "Glorious Enforcer").hasKeyword("Double Strike"));
        }
    }

    private void descent() {
        for (boolean permanent : List.of(false, true)) {
            Game game = fixture("Child of the Volcano", "Grizzly Bears");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            String name = permanent ? "descend-card-moved" : "descend-instant";
            if (permanent) {
                var bear = game.getAction().moveToGraveyard(onBoard(player, "Grizzly Bears"), null);
                game.getAction().moveToHand(bear, null);
            } else {
                addCard("Mountain", player);
                var shock = addCardToZone("Shock", player, ZoneType.Hand).getFirstSpellAbility();
                shock.setActivatingPlayer(player);
                if (!((PlayerControllerAi) player.getController()).playWithRollback(shock,
                        sa -> sa.getTargets().add(other))) throw new AssertionError("Expected to cast Shock");
                resolve(game);
            }
            begin(game, PhaseType.END_OF_TURN);
            trace(game, name, "announced");
            resolve(game);
            trace(game, name, "resolved");
        }
    }

    private static void traceTokens(Player player, String name, String type) {
        long tokens = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isToken() && card.getType().hasStringType(type)).count();
        System.out.printf("TRACE phase-trigger|%s|%d%n", name, tokens);
    }

    private void tokens() {
        Game game = fixture("Kemba, Kha Regent", "Grizzly Bears", "Lightning Greaves", "Bonesplitter");
        Player player = game.getPlayers().get(1);
        onBoard(player, "Lightning Greaves").attachToEntity(onBoard(player, "Kemba, Kha Regent"), null, false);
        onBoard(player, "Bonesplitter").attachToEntity(onBoard(player, "Grizzly Bears"), null, false);
        begin(game, PhaseType.UPKEEP);
        resolve(game);
        traceTokens(player, "kemba-own-equipment", "Cat");

        for (boolean equipmentLeaves : List.of(false, true)) {
            game = fixture("Kemba, Kha Regent", "Lightning Greaves");
            player = game.getPlayers().get(1);
            onBoard(player, "Lightning Greaves").attachToEntity(onBoard(player, "Kemba, Kha Regent"), null, false);
            begin(game, PhaseType.UPKEEP);
            game.getAction().moveToHand(onBoard(player, "Kemba, Kha Regent"), null);
            if (equipmentLeaves) game.getAction().moveToHand(onBoard(player, "Lightning Greaves"), null);
            resolve(game);
            traceTokens(player, equipmentLeaves ? "kemba-equipment-also-left" : "kemba-source-left", "Cat");
        }

        game = fixture("Mahadi, Emporium Master", "Grizzly Bears");
        player = game.getPlayers().get(1);
        Player other = game.getPlayers().get(0);
        addCard("Walking Corpse", other);
        addCard("Sol Ring", other);
        game.getAction().moveToGraveyard(onBoard(player, "Grizzly Bears"), null);
        game.getAction().moveToGraveyard(onBoard(other, "Sol Ring"), null);
        begin(game, PhaseType.END_OF_TURN);
        game.getAction().moveToGraveyard(onBoard(other, "Walking Corpse"), null);
        resolve(game);
        traceTokens(player, "mahadi-creatures-died", "Treasure");

        game = fixture("The Mycotyrant", "Island", "Forest");
        player = game.getPlayers().get(1);
        game.getAction().moveToGraveyard(onBoard(player, "Forest"), null);
        game.getAction().moveToGraveyard(onBoard(player, "Island"), null);
        begin(game, PhaseType.END_OF_TURN);
        resolve(game);
        traceTokens(player, "mycotyrant-descents", "Fungus");

        game = fixture("Baird, Argivian Recruiter", "Grizzly Bears");
        player = game.getPlayers().get(1);
        onBoard(player, "Grizzly Bears").setCounters(CounterEnumType.P1P1, 1);
        begin(game, PhaseType.END_OF_TURN);
        resolve(game);
        traceTokens(player, "baird-power-above-base", "Soldier");
    }

    private void sacrifice() {
        Game game = fixture("Grizzly Bears", "Watchwolf", "Darksteel Myr");
        Player player = game.getPlayers().get(1);
        addCard("Defiler of Souls", game.getPlayers().get(0));
        begin(game, PhaseType.UPKEEP);
        resolve(game);
        var graveyard = player.getCardsIn(ZoneType.Graveyard);
        if (graveyard.size() != 1) throw new AssertionError("Expected one sacrificed creature");
        System.out.printf("TRACE phase-trigger|defiler-sacrifice|%s%n", graveyard.getFirst().getName());
    }

    private static void announce(Player player, SpellAbility ability, GameObject target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability,
                sa -> sa.getTargets().add(target))) throw new AssertionError("Could not play " + ability);
        finish(player.getGame());
    }

    private void akroma() {
        Game game = fixture("Akroma, Vision of Ixidor", "Serra Angel", "Rograkh, Son of Rohgahh", "Slippery Bogle", "Island");
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        addCard("Serra Angel", other);
        begin(game, PhaseType.COMBAT_BEGIN);
        announce(player, addCardToZone("Jump", player, ZoneType.Hand).getFirstSpellAbility(),
                onBoard(player, "Rograkh, Son of Rohgahh"));
        resolve(game);
        for (String name : List.of("Akroma, Vision of Ixidor", "Serra Angel", "Rograkh, Son of Rohgahh", "Slippery Bogle")) {
            var card = onBoard(player, name);
            System.out.printf("TRACE phase-trigger|akroma-keywords|controller|%s|%d|%d%n", name, card.getNetPower(), card.getNetToughness());
        }
        var serra = onBoard(other, "Serra Angel");
        System.out.printf("TRACE phase-trigger|akroma-keywords|opponent|Serra Angel|%d|%d%n", serra.getNetPower(), serra.getNetToughness());
    }

    private void betor() {
        for (String test : List.of("low", "ten", "twenty", "forty", "below-forty-at-resolution")) {
            String[] board = switch (test) {
                case "low" -> new String[]{"Betor, Kin to All"};
                case "ten" -> new String[]{"Betor, Kin to All", "Ornithopter", "Memnite"};
                case "twenty" -> new String[]{"Betor, Kin to All", "Darksteel Colossus", "Grizzly Bears"};
                default -> new String[]{"Betor, Kin to All", "Darksteel Colossus", "Darksteel Colossus", "Darksteel Colossus"};
            };
            Game game = fixture(board);
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            player.getCardsIn(ZoneType.Battlefield).forEach(card -> card.setTapped(true));
            other.gainLife(1, null, null);
            begin(game, PhaseType.END_OF_TURN);
            if (test.equals("below-forty-at-resolution")) {
                game.getAction().moveToHand(onBoard(player, "Darksteel Colossus"), null);
            }
            resolve(game);
            int hand = player.getCardsIn(ZoneType.Hand).size();
            long tapped = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
            System.out.printf("TRACE phase-trigger|betor-%s|%d|%d|%d%n", test, hand, tapped, other.getLife());
        }
    }

    private void kes() {
        for (int initial : List.of(0, 8)) {
            Game game = fixture("Kes, Evolving Telepath");
            Player player = game.getPlayers().get(1);
            for (int i = 0; i < 8; i++) addCardToZone("Plains", player, ZoneType.Library);
            Card kes = onBoard(player, "Kes, Evolving Telepath");
            kes.setCounters(CounterEnumType.TIME, initial);
            begin(game, PhaseType.END_OF_TURN);
            resolve(game);
            boolean alive = !player.getCardsIn(ZoneType.Battlefield).isEmpty();
            int count = alive ? kes.getCounters(CounterEnumType.TIME) : 0;
            System.out.printf("TRACE phase-trigger|kes-%d|%b|%d|%d|%d%n", initial, alive, count,
                    player.getCardsIn(ZoneType.Hand).size(), player.getCardsIn(ZoneType.Graveyard).size());
        }
    }

    private void bloodsucker() {
        for (String test : List.of("normal", "prevented", "frozen")) {
            Game game = fixture("Creeping Bloodsucker");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            if (test.equals("frozen")) addCard("Platinum Emperion", other);
            Card healer = test.equals("prevented") ? addCard("Samite Healer", other) : null;
            begin(game, PhaseType.UPKEEP);
            if (healer != null) {
                healer.setSickness(false);
                announce(other, healer.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility)
                        .findFirst().orElseThrow(), other);
            }
            resolve(game);
            System.out.printf("TRACE phase-trigger|bloodsucker-%s|%d|%d%n", test, player.getLife(), other.getLife());
        }
    }

    private void odric() {
        for (boolean remove : List.of(false, true)) {
            Game game = fixture("Odric, Lunarch Marshal", "Farbog Revenant", "Giant Spider", "Grizzly Bears");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            addCard("Serra Angel", other);
            begin(game, PhaseType.COMBAT_BEGIN);
            if (remove) game.getAction().moveToHand(onBoard(player, "Giant Spider"), null);
            resolve(game);
            for (Card card : List.of(onBoard(player, "Grizzly Bears"), onBoard(other, "Serra Angel"))) {
                System.out.printf("TRACE phase-trigger|odric-%b|%s|%b|%b|%b|%b%n", remove, card.getName(),
                        card.hasKeyword("Reach"), card.hasKeyword("Skulk"), card.hasKeyword("Lifelink"), card.hasKeyword("Flying"));
            }
        }
    }

    private void surveil() {
        Game game = fixture("Sultai Ascendancy");
        Player player = game.getPlayers().get(1);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public ImmutablePair<CardCollection, CardCollection> arrangeForSurveil(CardCollection top) {
                return ImmutablePair.of(new CardCollection(top.get(1)), new CardCollection(top.get(0)));
            }
        });
        begin(game, PhaseType.UPKEEP);
        resolve(game);
        System.out.printf("TRACE phase-trigger|sultai-ascendancy|%s|%s%n",
                player.getCardsIn(ZoneType.Graveyard).getFirst().getName(),
                player.getCardsIn(ZoneType.Library).getFirst().getName());
    }

    private void library(Player player, String... names) {
        while (!player.getCardsIn(ZoneType.Library).isEmpty()) {
            player.getZone(ZoneType.Library).remove(player.getCardsIn(ZoneType.Library).getFirst());
        }
        for (String name : names) addCardToZone(name, player, ZoneType.Library);
    }

    private static String[] peekDecisions(Game game, Boolean look, Boolean show) {
        return peekDecisions(game, look, show, null);
    }

    private static String[] peekDecisions(Game game, Boolean look, Boolean show, Boolean move) {
        return peekDecisions(game, look, show, move, null);
    }

    private record LibraryPlay(boolean accept, GameEntity target, String face) {}

    private static String[] peekDecisions(Game game, Boolean look, Boolean show, Boolean move,
            LibraryPlay play) {
        Player peeker = game.getPlayers().get(1), other = game.getPlayers().get(0);
        String[] seen = {"-", "-"};
        for (Player viewer : List.of(peeker, other)) {
            viewer.dangerouslySetController(new PlayerControllerAi(game, viewer, viewer.getLobbyPlayer()) {
                @Override
                public boolean confirmTrigger(WrappedAbility wrapper) {
                    return look == null ? super.confirmTrigger(wrapper) : wrapper.isMandatory() || look;
                }

                @Override
                public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                        List<String> options, Card cardToShow, Map<String, Object> params) {
                    if (play != null && sa.getApi() == ApiType.Play) return play.accept();
                    if (move != null && sa.getApi() == ApiType.ChangeZone) return move;
                    return show == null ? super.confirmAction(sa, mode, message, options, cardToShow, params)
                            : show;
                }

                @Override
                public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                        DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                        Player targetedPlayer, Map<String, Object> params) {
                    if (play != null && ability.getApi() == ApiType.Play && options.size() == 1) {
                        return options.get(0);
                    }
                    return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional,
                            targetedPlayer, params);
                }

                @Override
                public SpellAbility getAbilityToPlay(Card host, List<SpellAbility> abilities,
                        ITriggerEvent event) {
                    if (play != null && play.face() != null) {
                        return abilities.stream().filter(a -> a.getCardState().getName().equals(play.face()))
                                .findFirst().orElseThrow();
                    }
                    return super.getAbilityToPlay(host, abilities, event);
                }

                @Override
                public boolean playSaFromPlayEffect(SpellAbility spell) {
                    if (play == null) return super.playSaFromPlayEffect(spell);
                    spell.setActivatingPlayer(viewer);
                    Card host = spell.getHostCard();
                    Card proposed = CardCopyService.getLKICopy(host);
                    proposed.setLKICMC(-1);
                    proposed.setLastKnownZone(game.getStackZone());
                    proposed.setCastFrom(host.getZone());
                    if (!spell.checkRestrictions(proposed, viewer)
                            || play.target() != null && !spell.canTarget(play.target())) return false;
                    if (!spell.getPayCosts().getTotalMana().isZero()) {
                        throw new AssertionError("Expected the printed mana cost to be replaced");
                    }
                    return playWithRollback(spell, sa -> {
                        if (play.target() != null) sa.getTargets().add(play.target());
                    });
                }

                @Override
                public String chooseSomeType(String kind, SpellAbility sa, Collection<String> valid,
                        boolean optional) {
                    if (sa.getHostCard().getName().equals("Gathering Stone")) return "Giant";
                    return super.chooseSomeType(kind, sa, valid, optional);
                }

                @Override
                public void reveal(CardCollectionView cards, ZoneType zone, Player owner,
                        String messagePrefix, boolean addSuffix) {
                    super.reveal(cards, zone, owner, messagePrefix, addSuffix);
                    if (owner == peeker && zone == ZoneType.Library && !cards.isEmpty()) {
                        seen[viewer == peeker ? 0 : 1] = cards.getFirst().getName();
                    }
                }

                @Override
                public CardCollection chooseCardsToDiscardFrom(Player discarder, SpellAbility sa,
                        CardCollection valid, int min, int max, CardCollectionView visible) {
                    if (show != null && List.of("Squeaking Pie Grubfellows", "Cunning Lethemancer")
                            .contains(sa.getHostCard().getName())) {
                        if (discarder != viewer || min != 1 || max != 1 || !show) {
                            throw new IllegalStateException("unexpected kinship discard choice");
                        }
                        return new CardCollection(valid.getFirst());
                    }
                    return super.chooseCardsToDiscardFrom(discarder, sa, valid, min, max, visible);
                }
            });
        }
        return seen;
    }

    private void kinshipVisibility() {
        for (String mode : List.of("pass-trigger", "pass-reveal", "ineligible", "reveal",
                "source-left", "changeling")) {
            Game game = fixture("Wandering Graybeard");
            Player player = game.getPlayers().get(1);
            String top = switch (mode) {
                case "ineligible" -> "Giant Spider";
                case "changeling" -> "Universal Automaton";
                default -> "Hill Giant";
            };
            library(player, top, "Mountain");
            String[] seen = peekDecisions(game, !mode.equals("pass-trigger"), !mode.equals("pass-reveal"));
            begin(game, PhaseType.UPKEEP);
            String scenario = "kinship-" + mode;
            trace(game, scenario, "announced");
            if (mode.equals("source-left")) {
                game.getAction().moveToGraveyard(onBoard(player, "Wandering Graybeard"), null);
            }
            resolve(game);
            trace(game, scenario, "resolved");
            System.out.printf("TRACE phase-trigger|%s|visibility|%s|%s%n", scenario, seen[0], seen[1]);
        }
    }

    private void kinshipEffects() {
        Game winnower = fixture("Winnower Patrol");
        library(winnower.getPlayers().get(1), "Llanowar Elves", "Mountain");
        peekDecisions(winnower, true, true);
        begin(winnower, PhaseType.UPKEEP);
        resolve(winnower);
        trace(winnower, "kinship-winnower", "resolved");

        Game consul = fixture("Pyroclast Consul", "Grizzly Bears");
        Player own = consul.getPlayers().get(1), other = consul.getPlayers().get(0);
        addCard("Rumbling Baloth", other);
        addCard("Grizzly Bears", other);
        library(own, "Spark Elemental", "Mountain");
        peekDecisions(consul, true, true);
        begin(consul, PhaseType.UPKEEP);
        resolve(consul);
        System.out.printf("TRACE phase-trigger|kinship-consul|%d|%d|%d|%d%n",
                onBoard(own, "Pyroclast Consul").getDamage(), onBoard(other, "Rumbling Baloth").getDamage(),
                own.getCardsIn(ZoneType.Graveyard).size(), other.getCardsIn(ZoneType.Graveyard).size());

        for (boolean show : List.of(false, true)) {
            Game game = fixture("Sensation Gorger");
            Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            library(player, "Goblin Piker", "Forest", "Island", "Plains", "Mountain");
            library(opponent, "Swamp", "Forest", "Island", "Mountain", "Plains");
            addCardToZone("Rumbling Baloth", player, ZoneType.Hand);
            addCardToZone("Grizzly Bears", opponent, ZoneType.Hand);
            peekDecisions(game, true, show);
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            trace(game, "kinship-gorger-" + show, "resolved");
            System.out.printf("TRACE phase-trigger|kinship-gorger-%b|counts|%d|%d|%d|%d%n", show,
                    player.getCardsIn(ZoneType.Hand).size(), opponent.getCardsIn(ZoneType.Hand).size(),
                    player.getCardsIn(ZoneType.Graveyard).size(), opponent.getCardsIn(ZoneType.Graveyard).size());
        }

        Game shaman = fixture("Wolf-Skull Shaman");
        Player elf = shaman.getPlayers().get(1);
        library(elf, "Elvish Visionary", "Mountain");
        String[] seen = peekDecisions(shaman, true, true);
        begin(shaman, PhaseType.UPKEEP);
        resolve(shaman);
        Card wolf = elf.getCreaturesInPlay().stream()
                .filter(card -> card.isToken() && card.getType().hasStringType("Wolf")).findFirst()
                .orElseThrow(() -> new AssertionError("Expected a Wolf after the peek and reveal "
                        + List.of(seen)));
        System.out.printf("TRACE phase-trigger|kinship-wolf|%d|%d%n", wolf.getNetPower(), wolf.getNetToughness());

        for (boolean show : List.of(false, true)) {
            Game game = fixture("Squeaking Pie Grubfellows");
            Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            library(player, "Goblin Piker", "Mountain");
            addCardToZone("Forest", opponent, ZoneType.Hand);
            addCardToZone("Grizzly Bears", opponent, ZoneType.Hand);
            peekDecisions(game, true, show);
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            var grave = opponent.getCardsIn(ZoneType.Graveyard);
            System.out.printf("TRACE phase-trigger|kinship-grubfellows-%b|%s|%d%n", show,
                    grave.isEmpty() ? "-" : grave.getFirst().getName(), opponent.getCardsIn(ZoneType.Hand).size());
        }
    }

    private void heraldsHorn() {
        for (String mode : List.of("reveal", "decline", "ineligible")) {
            Game game = fixture("Herald's Horn");
            Player player = game.getPlayers().get(1);
            String top = mode.equals("ineligible") ? "Giant Spider" : "Hill Giant";
            library(player, top, "Mountain");
            onBoard(player, "Herald's Horn").setChosenType("Giant");
            for (int i = 0; i < 3; i++) addCardToZone("Hill Giant", player, ZoneType.Hand);
            peekDecisions(game, true, !mode.equals("decline"));
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            trace(game, "heralds-horn-" + mode, "resolved");
        }
    }

    private void automaticKinship() {
        for (String mode : List.of("own", "enemy", "even", "better-enemy", "protection", "no-casualties",
                "forced-look")) {
            Game game = fixture("Pyroclast Consul");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            if (List.of("own", "even", "forced-look").contains(mode)) addCard("Grizzly Bears", player);
            if (mode.equals("better-enemy")) addCard("Llanowar Elves", player);
            if (mode.equals("protection")) addCard("Silver Knight", player);
            if (List.of("enemy", "even", "better-enemy").contains(mode)) addCard("Grizzly Bears", other);
            if (mode.equals("protection")) addCard("Darksteel Myr", other);
            library(player, "Spark Elemental", "Mountain");
            String[] seen = peekDecisions(game, mode.equals("forced-look") ? Boolean.TRUE : null, null);
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            System.out.printf("TRACE phase-trigger|consul-ai-%s|%s|%s|%d|%d|%d%n", mode, seen[0], seen[1],
                    player.getCardsIn(ZoneType.Graveyard).size(), other.getCardsIn(ZoneType.Graveyard).size(),
                    onBoard(player, "Pyroclast Consul").getDamage());
        }

        for (String scenario : List.of("3-in-play", "5-in-play", "8-in-play", "3-left", "8-left")) {
            int librarySize = Integer.parseInt(scenario.substring(0, 1));
            Game game = fixture("Sensation Gorger");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            String[] library = new String[librarySize];
            java.util.Arrays.fill(library, "Forest");
            library[0] = "Goblin Piker";
            library(player, library);
            library(other, "Swamp", "Forest", "Island", "Mountain", "Plains");
            String[] seen = peekDecisions(game, null, null);
            begin(game, PhaseType.UPKEEP);
            if (scenario.endsWith("-left")) {
                game.getAction().moveToGraveyard(onBoard(player, "Sensation Gorger"), null);
            }
            resolve(game);
            System.out.printf("TRACE phase-trigger|gorger-ai-%s|%s|%s|%d|%d%n", scenario, seen[0], seen[1],
                    player.getCardsIn(ZoneType.Hand).size(), other.getCardsIn(ZoneType.Hand).size());
        }
    }

    private void peekLibraryMoves() {
        for (String mode : List.of("creature", "planeswalker", "bottom-after-decline", "bottom-ineligible",
                "leave-ineligible", "leave-after-decline")) {
            Game game = fixture("Cabaretti Ascendancy");
            Player player = game.getPlayers().get(1);
            String top = switch (mode) {
                case "planeswalker" -> "Jace Beleren";
                case "bottom-ineligible", "leave-ineligible" -> "Forest";
                default -> "Grizzly Bears";
            };
            boolean show = Set.of("creature", "planeswalker", "bottom-ineligible").contains(mode);
            library(player, top, "Mountain");
            peekDecisions(game, true, show, mode.startsWith("bottom"));
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            var cards = player.getCardsIn(ZoneType.Library).stream().map(Card::getName).toList();
            System.out.printf("TRACE phase-trigger|cabaretti-%s|%s|%d%n", mode,
                    String.join(",", cards), player.getCardsIn(ZoneType.Hand).size());
        }

        for (String mode : List.of("land", "decline", "nonland")) {
            Game game = fixture("Into the Wilds", "Kazandu Nectarpot");
            Player player = game.getPlayers().get(1);
            library(player, mode.equals("nonland") ? "Grizzly Bears" : "Forest", "Mountain");
            peekDecisions(game, true, null, !mode.equals("decline"));
            begin(game, PhaseType.UPKEEP);
            resolve(game);
            trace(game, "into-the-wilds-" + mode, "resolved");
        }

        for (boolean entry : List.of(true, false)) {
            for (String mode : List.of("take", "mill-match", "mill-miss", "leave")) {
                Game game = entry ? fixture() : fixture("Gathering Stone");
                Player player = game.getPlayers().get(1);
                library(player, mode.equals("mill-miss") ? "Forest" : "Hill Giant", "Mountain");
                for (int i = 0; i < 3; i++) addCardToZone("Hill Giant", player, ZoneType.Hand);
                peekDecisions(game, true, mode.equals("take") || mode.equals("mill-miss"), mode.startsWith("mill"));
                if (entry) {
                    Card stone = addCardToZone("Gathering Stone", player, ZoneType.Hand);
                    game.getAction().moveToPlay(stone, player, null, AbilityKey.newMap());
                    finish(game);
                } else {
                    onBoard(player, "Gathering Stone").setChosenType("Giant");
                    begin(game, PhaseType.UPKEEP);
                }
                if (game.getStack().size() != 1) throw new AssertionError("Expected one Gathering Stone trigger");
                resolve(game);
                String scenario = "gathering-stone-" + (entry ? "entry-" : "upkeep-") + mode;
                trace(game, scenario, "resolved");
                var grave = player.getCardsIn(ZoneType.Graveyard);
                System.out.printf("TRACE phase-trigger|%s|graveyard|%s%n", scenario,
                        grave.isEmpty() ? "-" : grave.getFirst().getName());
            }
        }
    }

    private static void topCastCheckpoint(Game game, String scenario, String step, String[] seen) {
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        SpellAbility ability = game.getStack().isEmpty() ? null : game.getStack().peekAbility();
        String spell = ability == null || !ability.isSpell() ? "" : ability.getCardState().getName();
        var library = player.getCardsIn(ZoneType.Library);
        String top = library.isEmpty() ? "-" : library.getFirst().getName();
        var hand = player.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
        var grave = player.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList();
        System.out.printf("TRACE phase-trigger|%s|%s|%s|%s|%s|%s|%s|%d%n",
                scenario, step, spell, top, seen[1].equals(top) ? top : "-",
                String.join(",", hand), String.join(",", grave), other.getLife());
    }

    private static void resolveTopCast(Game game, String scenario, String[] seen) {
        game.getStack().resolveStack();
        finish(game);
        topCastCheckpoint(game, scenario, "cast", seen);
        resolve(game);
        topCastCheckpoint(game, scenario, "resolved", seen);
    }

    private void peekLibraryCasts() {
        for (String mode : List.of("bolt", "ice", "discard", "no-mana-cost", "unaffordable",
                "tax-paid", "tax-unpaid", "decline", "blocked", "nonspell")) {
            Game game = fixture("Galvanoth");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            String top = switch (mode) {
                case "ice" -> "Fire // Ice";
                case "discard", "unaffordable" -> "Tormenting Voice";
                case "no-mana-cost" -> "Ancestral Vision";
                case "nonspell" -> "Grizzly Bears";
                default -> "Lightning Bolt";
            };
            boolean automatic = Set.of("unaffordable", "blocked", "tax-unpaid").contains(mode);
            if (mode.equals("blocked")) addCard("Drannith Magistrate", other);
            if (mode.equals("discard")) addCardToZone("Swamp", player, ZoneType.Hand);
            if (mode.startsWith("tax-")) addCard("Thorn of Amethyst", other);
            if (mode.equals("tax-paid")) addCard("Wastes", player);
            GameEntity target = switch (mode) {
                case "bolt", "tax-paid" -> other;
                case "no-mana-cost" -> player;
                case "ice" -> addCard("Grizzly Bears", other);
                default -> null;
            };
            library(player, top, "Island", "Forest", "Plains", "Mountain");
            String[] seen = peekDecisions(game, true, true, null,
                    automatic ? null : new LibraryPlay(!mode.equals("decline"), target, mode.equals("ice") ? "Ice" : null));
            begin(game, PhaseType.UPKEEP);
            resolveTopCast(game, "galvanoth-" + mode, seen);
            if (mode.equals("tax-paid") && !onBoard(player, "Wastes").isTapped()) {
                throw new AssertionError("Expected the land to pay the tax");
            }
        }

        for (String mode : List.of("cast", "keep", "private", "land")) {
            Game game = fixture("Leaf-Crowned Elder");
            Player player = game.getPlayers().get(1);
            if (mode.equals("land")) {
                Card elder = onBoard(player, "Leaf-Crowned Elder");
                CardType types = new CardType(elder.getType());
                types.add("Dryad");
                elder.getCurrentState().setType(types);
            }
            library(player, mode.equals("land") ? "Dryad Arbor" : "Elvish Visionary", "Plains", "Mountain");
            String[] seen = peekDecisions(game, true, !mode.equals("private"), null,
                    new LibraryPlay(!mode.equals("keep"), null, null));
            begin(game, PhaseType.UPKEEP);
            resolveTopCast(game, "leaf-crowned-elder-" + mode, seen);
            if (mode.equals("land") && (player.getLandsPlayedThisTurn() != 1
                    || !onBoard(player, "Dryad Arbor").isInPlay())) {
                throw new AssertionError("The land play should enter and count against the turn's limit");
            }
        }

        for (String mode : List.of("cast", "declined", "opponent-only", "noncreature", "prohibited")) {
            Game game = fixture("Descendants' Path");
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            addCard("Grizzly Bears", mode.equals("opponent-only") ? other : player);
            if (mode.equals("prohibited")) addCard("Drannith Magistrate", other);
            library(player, mode.equals("noncreature") ? "Forest" : "Runeclaw Bear", "Plains", "Mountain");
            String[] seen = peekDecisions(game, true, true, null, mode.equals("prohibited") ? null
                    : new LibraryPlay(!mode.equals("declined"), null, null));
            begin(game, PhaseType.UPKEEP);
            resolveTopCast(game, "descendants-path-" + mode, seen);
        }
    }

    private void discardHands() {
        Game game = fixture("Sire of Insanity");
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        addCardToZone("Forest", player, ZoneType.Hand);
        addCardToZone("Mountain", player, ZoneType.Hand);
        addCardToZone("Grizzly Bears", other, ZoneType.Hand);
        begin(game, PhaseType.END_OF_TURN);
        resolve(game);
        System.out.printf("TRACE phase-trigger|sire-of-insanity|%d|%d|%d|%d%n",
                player.getCardsIn(ZoneType.Hand).size(), other.getCardsIn(ZoneType.Hand).size(),
                player.getCardsIn(ZoneType.Graveyard).size(), other.getCardsIn(ZoneType.Graveyard).size());

        Game cunning = fixture("Cunning Lethemancer");
        player = cunning.getPlayers().get(1);
        other = cunning.getPlayers().get(0);
        addCardToZone("Forest", player, ZoneType.Hand);
        addCardToZone("Mountain", player, ZoneType.Hand);
        addCardToZone("Grizzly Bears", other, ZoneType.Hand);
        addCardToZone("Plains", other, ZoneType.Hand);
        peekDecisions(cunning, true, true);
        begin(cunning, PhaseType.UPKEEP);
        resolve(cunning);
        System.out.printf("TRACE phase-trigger|cunning-lethemancer|%s|%s%n",
                player.getCardsIn(ZoneType.Graveyard).getFirst().getName(),
                other.getCardsIn(ZoneType.Graveyard).getFirst().getName());
    }

    public static void main(String[] args) {
        try {
            PhaseTriggerTrace trace = new PhaseTriggerTrace();
            trace.initializeModel();
            trace.upkeep();
            trace.manaVault();
            trace.mechanizedProduction();
            trace.combat();
            trace.endStep();
            trace.choices();
            trace.amounts();
            trace.descent();
            trace.tokens();
            trace.sacrifice();
            trace.akroma();
            trace.betor();
            trace.kes();
            trace.bloodsucker();
            trace.odric();
            trace.surveil();
            trace.kinshipVisibility();
            trace.kinshipEffects();
            trace.heraldsHorn();
            trace.automaticKinship();
            trace.peekLibraryMoves();
            trace.peekLibraryCasts();
            trace.discardHands();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
