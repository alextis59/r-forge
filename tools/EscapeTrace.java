package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.ColorSet;
import forge.card.MagicColor;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class EscapeTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player controller = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().get(1);
        controller.setTeam(0);
        opponent.setTeam(1);
        controller.setLife(20, null);
        opponent.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, controller);
        return game;
    }

    private static Card find(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static List<SpellAbility> escapes(Player player, Card card) {
        return GameActionUtil.getAlternativeCosts(card.getFirstSpellAbility(), player, false)
                .stream().filter(SpellAbility::isEscape).toList();
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Some announcements queue more triggers.
        }
    }

    private static void announce(Player player, SpellAbility ability, GameEntity target, int x) {
        ability.setActivatingPlayer(player);
        ability.resetTargets();
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            if (target != null) cast.getTargets().add(target);
            if (cast.costHasManaX()) cast.setXManaCostPaid(x);
        })) {
            throw new AssertionError("Unable to play " + ability + " for " + player);
        }
        finish(player.getGame());
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolveAll(Game game) {
        while (!game.getStack().isEmpty() && !game.isGameOver()) resolve(game);
    }

    private void runEndStep() {
        Game game = fixture();
        Player controller = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().get(1);
        addCard("Underworld Breach", controller);
        addCard("Mountain", controller);
        for (String name : List.of("Shock", "Forest", "Island", "Swamp", "Plains")) {
            addCardToZone(name, controller, ZoneType.Graveyard);
        }
        Card hydra = addCardToZone("Polukranos, Unchained", controller, ZoneType.Graveyard);
        finish(game);
        if (escapes(controller, hydra).size() != 2) throw new AssertionError("Expected both escape costs");
        game.getPhaseHandler().devModeSet(PhaseType.MAIN2, opponent);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN)) throw new AssertionError("Expected end step");
        finish(game);
        Card shock = find(controller, ZoneType.Graveyard, "Shock");
        var choices = escapes(controller, shock);
        System.out.printf("TRACE escape|breach-end-queued|%d|%d%n", game.getStack().size(), choices.size());
        announce(controller, choices.getFirst(), opponent, 0);
        resolve(game);
        Card returned = find(controller, ZoneType.Graveyard, "Shock");
        if (escapes(controller, returned).size() != 1) throw new AssertionError("Breach should still grant escape");
        System.out.printf("TRACE escape|breach-end-response|%d|%d|%d%n", game.getStack().size(),
                controller.getCardsIn(ZoneType.Exile).size(), opponent.getLife());
        resolve(game);
        System.out.printf("TRACE escape|breach-end-resolved|%d|%d%n", game.getStack().size(),
                escapes(controller, returned).size());
    }

    private void runBreachLoop() {
        Game game = fixture();
        Player controller = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().get(1);
        addCards("Mountain", 2, controller);
        addCard("Lion's Eye Diamond", controller);
        for (int i = 0; i < 3; i++) {
            addCardToZone("Forest", controller, ZoneType.Graveyard);
            addCardToZone("Forest", controller, ZoneType.Hand);
        }
        for (int i = 0; i < 16; i++) addCardToZone("Forest", controller, ZoneType.Library);
        for (int i = 0; i < 12; i++) addCardToZone("Island", opponent, ZoneType.Library);
        addCardToZone("Brain Freeze", controller, ZoneType.Hand);
        Card breach = addCardToZone("Underworld Breach", controller, ZoneType.Hand);
        PlayerControllerAi sequencer = new PlayerControllerAi(game, controller, controller.getLobbyPlayer()) {
            @Override public byte chooseColor(String message, SpellAbility ability, ColorSet colors) {
                return MagicColor.BLUE;
            }

            @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.isCopied()) ability.setMayChooseNewTargets(false);
                }
                super.orderAndPlaySimultaneousSa(abilities);
            }
        };
        controller.runWithController(() -> {
            announce(controller, breach.getFirstSpellAbility(), null, 0);
            resolveAll(game);
            for (int round = 1; round <= 2; round++) {
                Card diamond = find(controller, ZoneType.Battlefield, "Lion's Eye Diamond");
                SpellAbility mana = diamond.getSpellAbilities().stream().filter(SpellAbility::isManaAbility).findFirst().orElseThrow();
                announce(controller, mana, null, 0);
                Card spent = find(controller, ZoneType.Graveyard, "Lion's Eye Diamond");
                announce(controller, escapes(controller, spent).getFirst(), null, 0);
                resolveAll(game);
                Card freeze = find(controller, ZoneType.Graveyard, "Brain Freeze");
                announce(controller, escapes(controller, freeze).getFirst(), round == 1 ? controller : opponent, 0);
                resolve(game);
                int spells = game.getStack().size();
                resolveAll(game);
                System.out.printf("TRACE escape|breach-loop-%d|%d|%d|%d|%d%n", round, spells,
                        controller.getCardsIn(ZoneType.Exile).size(), controller.getCardsIn(ZoneType.Library).size(),
                        opponent.getCardsIn(ZoneType.Library).size());
            }
            opponent.drawCards(1);
            finish(game);
            System.out.printf("TRACE escape|breach-loop-draw|%b%n", game.isGameOver());
        }, sequencer);
    }

    private void runMasterOfKeys() {
        Game game = fixture();
        Player controller = game.getPlayers().getFirst();
        for (String land : List.of("Plains", "Island", "Swamp", "Swamp", "Swamp")) addCard(land, controller);
        for (int i = 0; i < 10; i++) addCardToZone("Forest", controller, ZoneType.Library);
        Card anthem = addCardToZone("Glorious Anthem", controller, ZoneType.Graveyard);
        Card shock = addCardToZone("Shock", controller, ZoneType.Graveyard);
        Card master = addCardToZone("The Master of Keys", controller, ZoneType.Hand);
        announce(controller, master.getFirstSpellAbility(), null, 2);
        resolveAll(game);
        Card entered = find(controller, ZoneType.Battlefield, "The Master of Keys");
        System.out.printf("TRACE escape|master-of-keys|%d|%d|%d|%d%n", entered.getCounters(CounterEnumType.P1P1),
                controller.getCardsIn(ZoneType.Library).size(), escapes(controller, anthem).size(), escapes(controller, shock).size());
    }

    private void runPrintedMana() {
        Game game = fixture();
        Player controller = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().get(1);
        addCard("Underworld Breach", controller);
        for (String land : List.of("Mountain", "Swamp", "Forest", "Island", "Island", "Island", "Island")) {
            addCard(land, controller);
        }
        Card banefire = addCardToZone("Banefire", controller, ZoneType.Graveyard);
        for (int i = 0; i < 3; i++) addCardToZone("Forest", controller, ZoneType.Graveyard);
        finish(game);
        announce(controller, escapes(controller, banefire).getFirst(), opponent, 2);
        resolveAll(game);

        Card hydra = addCardToZone("Polukranos, Unchained", controller, ZoneType.Graveyard);
        for (int i = 0; i < 3; i++) addCardToZone("Forest", controller, ZoneType.Graveyard);
        finish(game);
        SpellAbility granted = escapes(controller, hydra).stream()
                .filter(ability -> ability.getPayCosts().getTotalMana().getCMC() == 4).findFirst().orElseThrow();
        announce(controller, granted, null, 0);
        resolveAll(game);
        Card entered = find(controller, ZoneType.Battlefield, "Polukranos, Unchained");
        System.out.printf("TRACE escape|breach-x-and-printed|%d|%d|%d%n", opponent.getLife(),
                entered.getCounters(CounterEnumType.P1P1), controller.getCardsIn(ZoneType.Exile).size());
    }

    private static List<SpellAbility> libraryCasts(Player controller, Card card) {
        return GameActionUtil.getAlternativeCosts(card.getFirstSpellAbility(), controller, false)
                .stream().filter(SpellAbility::canPlay).toList();
    }

    private void runHelm() {
        for (String label : List.of("limit", "creature", "cage", "leyline", "shuffle")) {
            Game game = fixture();
            Player caster = game.getPlayers().getFirst();
            Player foe = game.getPlayers().get(1);
            Card helm = addCard("Helm of Obedience", caster);
            addCards("Island", 3, caster);
            if (label.equals("cage")) addCard("Grafdigger's Cage", foe);
            if (label.equals("leyline")) addCard("Leyline of the Void", caster);
            List<String> library = label.equals("shuffle") ? List.of("Blightsteel Colossus")
                    : List.of("Forest", "Grizzly Bears", "Island");
            for (String name : library) addCardToZone(name, foe, ZoneType.Library);
            finish(game);
            SpellAbility activation = helm.getSpellAbilities().stream()
                    .filter(ability -> ability.hasParam("MaxRepeat")).findFirst().orElseThrow();
            announce(caster, activation, foe, label.equals("creature") || label.equals("cage") ? 3 : 1);
            resolveAll(game);
            boolean retained = caster.getCardsIn(ZoneType.Battlefield).stream()
                    .anyMatch(card -> card.getName().equals("Helm of Obedience"));
            boolean stolen = caster.getCardsIn(ZoneType.Battlefield).stream()
                    .anyMatch(card -> card.getName().equals("Grizzly Bears") && card.getOwner().equals(foe));
            System.out.printf("TRACE escape|helm-%s|%b|%b|%d|%d|%d%n", label, retained, stolen,
                    foe.getCardsIn(ZoneType.Library).size(), foe.getCardsIn(ZoneType.Graveyard).size(),
                    foe.getCardsIn(ZoneType.Exile).size());
            if (label.equals("leyline")) {
                if (game.isGameOver()) throw new AssertionError("Milling an empty library should not end the game");
                foe.drawCards(1);
                finish(game);
                System.out.printf("TRACE escape|helm-draw|%b%n", foe.hasLost());
            }
        }
        FlatMonteCarloComboAssemblyTest original = new FlatMonteCarloComboAssemblyTest();
        original.theComboIsPutTogetherWhenAllItsCardsAreInHand("Leyline of the Void + Helm of Obedience");
        System.out.println("Java passed the original Leyline of the Void + Helm of Obedience combo assembly scenario.");
    }

    private void runWelder() {
        for (String label : List.of("bauble", "cage")) {
            Game game = fixture();
            Player caster = game.getPlayers().getFirst();
            Player foe = game.getPlayers().get(1);
            Card welder = addCard("Goblin Welder", caster);
            welder.setSickness(false);
            Card bauble = addCard("Mishra's Bauble", foe);
            Card cage = addCard("Grafdigger's Cage", foe);
            Card sacrifice = label.equals("cage") ? cage : bauble;
            Card thopter = addCardToZone("Ornithopter", foe, ZoneType.Graveyard);
            finish(game);
            SpellAbility activation = welder.getSpellAbilities().stream()
                    .filter(ability -> ability.getSubAbility() != null).findFirst().orElseThrow();
            activation.setActivatingPlayer(caster);
            if (!((PlayerControllerAi) caster.getController()).playWithRollback(activation, cast -> {
                cast.getTargets().add(sacrifice);
                cast.getSubAbility().getTargets().add(thopter);
            })) throw new AssertionError("Unable to activate Goblin Welder");
            resolveAll(game);
            boolean sacrificed = foe.getCardsIn(ZoneType.Graveyard).stream()
                    .anyMatch(card -> card.getName().equals(sacrifice.getName()));
            boolean retained = foe.getCardsIn(ZoneType.Graveyard).stream()
                    .anyMatch(card -> card.getName().equals("Ornithopter"));
            System.out.printf("%s escape|welder-%s|%b|%b%n", label.equals("cage") ? "DIVERGENCE" : "TRACE",
                    label, sacrificed, retained);
        }
    }

    private void runEntryRestrictions() {
        for (String label : List.of("cage", "runestone")) {
            String restriction = label.equals("cage") ? "Grafdigger's Cage" : "Weathered Runestone";
            Game casting = fixture();
            Player caster = casting.getPlayers().getFirst();
            Player foe = casting.getPlayers().get(1);
            addCard("Underworld Breach", caster);
            addCard("Mystic Forge", caster);
            addCard("Mountain", caster);
            addCard("Island", caster);
            Card lock = addCard(restriction, foe);
            Card shock = addCardToZone("Shock", caster, ZoneType.Graveyard);
            for (String name : List.of("Forest", "Island", "Swamp")) addCardToZone(name, caster, ZoneType.Graveyard);
            Card ring = addCardToZone("Sol Ring", caster, ZoneType.Library);
            finish(casting);
            var escape = escapes(caster, shock).getFirst();
            escape.setActivatingPlayer(caster);
            escape.resetTargets();
            escape.getTargets().add(foe);
            boolean escapeAllowed = ComputerUtil.playStack(escape, caster, casting);
            var library = libraryCasts(caster, ring).getFirst();
            library.setActivatingPlayer(caster);
            boolean libraryAllowed = ComputerUtil.playStack(library, caster, casting);
            if (escapeAllowed || libraryAllowed || !casting.getStack().isEmpty()) {
                throw new AssertionError(restriction + " allowed a restricted cast");
            }
            casting.getAction().moveToGraveyard(lock, null);
            finish(casting);
            shock = find(caster, ZoneType.Graveyard, "Shock");
            ring = find(caster, ZoneType.Library, "Sol Ring");
            announce(caster, escapes(caster, shock).getFirst(), foe, 0);
            resolve(casting);
            announce(caster, libraryCasts(caster, ring).getFirst(), null, 0);
            resolve(casting);
            System.out.printf("TRACE escape|restriction-%s-cast|%b|%b|%d|%d%n", label, escapeAllowed,
                    libraryAllowed, foe.getLife(), caster.getCardsIn(ZoneType.Exile).size());

            Game reanimate = fixture();
            Player reanimator = reanimate.getPlayers().getFirst();
            addCard(restriction, reanimate.getPlayers().get(1));
            addCard("Swamp", reanimator);
            addCards("Plains", 4, reanimator);
            Card bear = addCardToZone("Grizzly Bears", reanimator, ZoneType.Graveyard);
            addCardToZone("Glorious Anthem", reanimator, ZoneType.Graveyard);
            Card spell = addCardToZone("Reanimate", reanimator, ZoneType.Hand);
            Card replenish = addCardToZone("Replenish", reanimator, ZoneType.Hand);
            finish(reanimate);
            announce(reanimator, spell.getFirstSpellAbility(), bear, 0);
            resolveAll(reanimate);
            announce(reanimator, replenish.getFirstSpellAbility(), null, 0);
            resolveAll(reanimate);
            System.out.printf("TRACE escape|restriction-%s-reanimate|%d|%b|%b%n", label, reanimator.getLife(),
                    reanimator.getCardsIn(ZoneType.Graveyard).stream().anyMatch(card -> card.getName().equals("Grizzly Bears")),
                    reanimator.getCardsIn(ZoneType.Battlefield).stream().anyMatch(card -> card.getName().equals("Glorious Anthem")));

            Game manifest = fixture();
            Player owner = manifest.getPlayers().getFirst();
            addCard(restriction, manifest.getPlayers().get(1));
            addCards("Forest", 2, owner);
            addCards("Island", 3, owner);
            addCardToZone("Grizzly Bears", owner, ZoneType.Library);
            addCardToZone("Sol Ring", owner, ZoneType.Library);
            addCardToZone("Island", owner, ZoneType.Library);
            addCardToZone("Dryad Arbor", owner, ZoneType.Graveyard);
            addCardToZone("Forest", owner, ZoneType.Graveyard);
            finish(manifest);
            Card ambush = addCardToZone("Ethereal Ambush", owner, ZoneType.Hand);
            announce(owner, ambush.getFirstSpellAbility(), null, 0);
            resolveAll(manifest);
            System.out.printf("TRACE escape|restriction-%s-manifest|%b|%s%n", label,
                    owner.getCardsIn(ZoneType.Battlefield).stream().anyMatch(Card::isFaceDown),
                    String.join(",", owner.getCardsIn(ZoneType.Library).stream().map(Card::getName).toList()));
            addCard("Tropical Island", owner);
            addCards("Island", 3, owner);
            Card reclamation = addCardToZone("Splendid Reclamation", owner, ZoneType.Hand);
            announce(owner, reclamation.getFirstSpellAbility(), null, 0);
            resolveAll(manifest);
            System.out.printf("TRACE escape|restriction-%s-lands|%b|%d%n", label,
                    owner.getCardsIn(ZoneType.Battlefield).stream().anyMatch(card -> card.getName().equals("Dryad Arbor")),
                    owner.getCardsIn(ZoneType.Battlefield).stream().filter(card -> card.getName().equals("Forest")).count());
        }
    }

    public static void main(String[] args) {
        try {
            EscapeTrace trace = new EscapeTrace();
            trace.initializeModel();
            trace.runEndStep();
            trace.runBreachLoop();
            trace.runMasterOfKeys();
            trace.runPrintedMana();
            trace.runEntryRestrictions();
            trace.runWelder();
            trace.runHelm();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
