package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.StringJoiner;
import java.util.function.Consumer;
import java.util.stream.Collectors;

/** A fixed public-action trace using the pinned desktop fixture and the real AI payment path. */
public final class CastingTrace extends AITest {
    private static String names(Iterable<Card> cards) {
        List<String> names = new ArrayList<>();
        for (Card c : cards) names.add(c.getName());
        Collections.sort(names);
        return String.join(",", names);
    }

    private static String creatureBoard(Player p) {
        return p.getCreaturesInPlay().stream().map(c -> c.getName() + "/" + c.getDamage() + "/" + c.getCounters(forge.game.card.CounterEnumType.P1P1) + "/" + c.getCounters(forge.game.card.CounterEnumType.M1M1) + "/" + c.isTapped())
                .sorted().collect(Collectors.joining(","));
    }
    static void traceCreatureBoard(String mode, String step, Game g, Player p, Player q) {
        String effects = p.getCardsIn(ZoneType.Command).stream().map(Card::getName)
                .filter(name -> !name.equals("Keyword Effects"))
                .map(name -> name.replaceAll("\\([0-9]+\\)", "(#)")).sorted().collect(Collectors.joining(","));
        System.out.println("TRACE " + mode + "-" + step + "|" + p.getLife() + "|" + q.getLife() + "|" + creatureBoard(p) + "|" + creatureBoard(q) + "|" + effects + "|" + g.getStack().size());
    }
    private static String state(Player player) {
        int tapped = 0;
        for (Card c : player.getCardsIn(ZoneType.Battlefield)) {
            if (c.isTapped()) tapped++;
        }
        return player.getLife() + "/" + tapped + "/" + names(player.getCardsIn(ZoneType.Hand))
            + "/" + names(player.getCardsIn(ZoneType.Graveyard));
    }

    private static void trace(String step, Game g, Player active, Player opponent) {
        System.out.println("TRACE " + step + "|" + state(active) + "|" + state(opponent)
            + "|" + g.getStack().size() + "/" + names(g.getCardsIn(ZoneType.Stack)));
    }

    boolean cast(Card card, Player player, Consumer<SpellAbility> choose) {
        SpellAbility sa = card.getFirstSpellAbility();
        sa.setActivatingPlayer(player);
        return ((PlayerControllerAi) player.getController()).playWithRollback(sa, choose);
    }

    private void runTrace() {
        initializeModel();
        Game game = initAndCreateGame();
        Player active = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCard("Mountain", active); addCard("Mountain", active); addCard("Plains", active);
        addCard("Island", opponent); addCard("Island", opponent);
        Card bolt = addCardToZone("Lightning Bolt", active, ZoneType.Hand);
        Card shock = addCardToZone("Shock", active, ZoneType.Hand);
        Card helix = addCardToZone("Lightning Helix", active, ZoneType.Hand);
        Card counter = addCardToZone("Counterspell", opponent, ZoneType.Hand);
        game.getAction().checkStateEffects(true);
        trace("start", game, active, opponent);
        if (cast(bolt, active, null)) throw new AssertionError("illegal cast succeeded");
        trace("reject", game, active, opponent);
        if (!cast(shock, active, sa -> sa.getTargets().add(opponent))) throw new AssertionError("Shock failed");
        trace("cast", game, active, opponent);
        SpellAbility target = game.getStack().peekAbility();
        if (!cast(counter, opponent, sa -> sa.getTargets().add(target))) throw new AssertionError("counter failed");
        trace("respond", game, active, opponent);
        game.getStack().resolveStack();
        trace("counter", game, active, opponent);
        if (!cast(helix, active, sa -> sa.getTargets().add(opponent))) throw new AssertionError("Helix failed");
        trace("cast-again", game, active, opponent);
        game.getStack().resolveStack();
        trace("resolve", game, active, opponent);
    }

    private void traceTokens(String step, Game game, Player player) {
        List<String> tokens = new ArrayList<>();
        for (Card c : player.getCardsIn(ZoneType.Battlefield)) {
            if (c.isToken()) {
                tokens.add(c.getName() + ":" + c.getNetPower() + "/" + c.getNetToughness()
                        + ":" + c.isSick() + ":" + c.isTapped());
            }
        }
        Collections.sort(tokens);
        System.out.println("TRACE " + step + "|" + state(player) + "|" + game.getStack().size()
                + "|" + names(player.getCardsIn(ZoneType.Battlefield)) + "|" + String.join(",", tokens));
    }

    private long runTokenSequence(boolean verbose) {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1);
        ai.setLife(20, null);
        for (Player p : game.getPlayers()) fillLibrary(p, 8);
        addCards("Forest", 4, ai);
        Card call = addCardToZone("Call the Scions", ai, ZoneType.Hand);
        Card myr = addCardToZone("Darksteel Myr", ai, ZoneType.Hand);
        game.getAction().checkStateEffects(true);
        if (verbose) traceTokens("before-tokens", game, ai);
        long start = System.nanoTime();
        if (!cast(call, ai, null)) throw new AssertionError("Call the Scions failed");
        if (verbose) traceTokens("cast-token-spell", game, ai);
        game.getStack().resolveStack();
        if (verbose) traceTokens("created-tokens", game, ai);
        if (!cast(myr, ai, null)) throw new AssertionError("Scions could not pay for Darksteel Myr");
        if (verbose) traceTokens("sacrificed-for-mana", game, ai);
        game.getStack().resolveStack();
        long elapsed = System.nanoTime() - start;
        if (verbose) traceTokens("resolved-myr", game, ai);
        if (!ai.getCardsIn(ZoneType.Battlefield).anyMatch(c -> c.getName().equals("Darksteel Myr")) || ai.getCardsIn(ZoneType.Battlefield).size() != 5
                || ai.getCardsIn(ZoneType.Hand).size() != 0 || game.getStack().size() != 0) {
            throw new AssertionError("unexpected final board");
        }
        return elapsed;
    }

    private long stationSequence() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1);
        addCard("Forest", p);
        Card helper = addCard("Grizzly Bears", p);
        Card ship = addCard("Wurmwall Sweeper", p);
        Card growth = addCardToZone("Giant Growth", p, ZoneType.Hand);
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        finishSpyAction(g);
        long start = System.nanoTime();
        SpellAbility station = ship.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility() && !sa.isManaAbility()).findFirst().orElseThrow();
        station.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(station, null)) throw new AssertionError("station payment");
        finishSpyAction(g);
        if (!cast(growth, p, sa -> sa.getTargets().add(helper))) throw new AssertionError("pump station payment");
        g.getStack().resolveStack();
        finishSpyAction(g);
        g.getStack().resolveStack();
        finishSpyAction(g);
        long elapsed = System.nanoTime() - start;
        if (ship.getCounters(forge.game.card.CounterEnumType.CHARGE) != 5 || ship.getNetPower() != 2
                || ship.getNetToughness() != 2 || !ship.hasKeyword(forge.game.keyword.Keyword.FLYING)
                || !helper.isTapped() || !p.getCardsIn(ZoneType.Hand).isEmpty() || !g.getStack().isEmpty()) {
            throw new AssertionError("unexpected station outcome");
        }
        return elapsed;
    }

    private long morphSequence() {
        Game g=initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1);q.setTeam(0);q.setLife(20,null);
        addCards("Swamp",3,p);
        Card ripper=addCardToZone("Ruthless Ripper",p,ZoneType.Hand);
        addCardToZone("Doom Blade",p,ZoneType.Hand);
        moveToMain2(g,p);
        long start=System.nanoTime();
        SpellAbility down=ripper.getSpellAbilities().stream().filter(SpellAbility::isCastFaceDown).findFirst().orElseThrow();
        down.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(down,null)) throw new AssertionError("cast morph");
        g.getStack().resolveStack();finishSpyAction(g);
        Card body=p.getCreaturesInPlay().getFirst();
        SpellAbility up=body.getAllPossibleAbilities(p,false).stream().filter(SpellAbility::isTurnFaceUp).findFirst().orElseThrow();
        up.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(up,null)) throw new AssertionError("turn morph up");
        finishSpyAction(g);
        g.getStack().resolveStack();finishSpyAction(g);
        long elapsed=System.nanoTime()-start;
        if(q.getLife()!=18 || body.isFaceDown() || !g.getStack().isEmpty() || p.getCardsIn(ZoneType.Hand).size()!=1)
            throw new AssertionError("unexpected morph outcome");
        return elapsed;
    }

    private long targetChoicesSequence() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        Card spell = addCardToZone("Incremental Growth", p, ZoneType.Hand);
        addCards("Forest",5,p);
        Card first=addCard("Forest Bear",p);
        addCard("Flying Men",q);
        Card second=addCard("Runeclaw Bear",p);
        addCard("Water Elemental",q);
        Card third=addCard("Grizzly Bears",p);
        moveToMain2(g,p);
        long start = System.nanoTime();
        var picker = new forge.ai.simulation.SpellAbilityPicker(p);
        SpellAbility choice = picker.chooseSpellAbilityToPlay(null);
        long elapsed = System.nanoTime() - start;
        if (choice == null || choice.getHostCard() != spell || picker.getNumSimulations() != 60) {
            throw new AssertionError("expected Incremental Growth and 60 simulations");
        }
        List<Card> targets = List.of(choice.getTargetCard(), choice.getSubAbility().getTargetCard(), choice.getSubAbility().getSubAbility().getTargetCard());
        if (!targets.containsAll(List.of(first,second,third))) throw new AssertionError(targets);
        return elapsed;
    }

    private void benchmark(String mode) {
        initializeModel();
        for (int round = -2; round < 7; round++) {
            long nanos = 0;
            for (int sequence = 0; sequence < 100; sequence++) {
                nanos += switch (mode) {
                    case "--altar-bench" -> runSacrificeSequence(false, false);
                    case "--dredge-bench" -> runDredgeSequence();
                    case "--station-bench" -> stationSequence();
                    case "--blink-bench" -> BlinkTrace.benchmark(this);
                    case "--creature-layers-bench" -> CreatureLayersTrace.benchmark(this);
                    case "--tide-bench" -> HighTideTrace.cycle(this, false);
                    case "--donate-bench" -> DonateTrace.benchmark(this);
                    case "--karn-restart-bench" -> KarnRestartTrace.benchmark(this);
                    case "--persist-bench" -> PersistTrace.benchmark(this);
                    case "--atog-bench" -> AtogTrace.benchmark(this);
                    case "--heliod-bench" -> HeliodTrace.benchmark(this);
                    case "--loyalty-bench" -> LoyaltyTrace.benchmark(this);
                    case "--flanking-bench" -> FlankingTrace.benchmark(this);
                    case "--redirection-bench" -> SplitDamageTrace.benchmark(this);
                    case "--graveyard-bench" -> foreignGraveyardSequence("flashback",false);
                    case "--heist-bench" -> heistSequence();
                    case "--beam-bench" -> graveyardKeywordSequence("second-bear",false);
                    case "--ninjutsu-bench" -> ninjutsuSequence("draw", false);
                    case "--morph-bench" -> morphSequence();
                    case "--target-choices-bench" -> targetChoicesSequence();
                    case "--selection-bench" -> selectionSequence("Preordain",false);
                    case "--vial-bench" -> vialSequence("respond", false);
                    case "--stiflenought-bench" -> stiflenoughtSequence("Stifle", false);
                    case "--spy-bench" -> runSpySequence(false, false);
                    case "--oracle-bench" -> runOracleSequence(2, false);
                    case "--filter-bench" -> runFilterPayments(false);
                    default -> runTokenSequence(false);
                };
            }
            if (round >= 0) System.out.println("BENCH " + nanos);
        }
    }

    private void tracePayment(String step, Game g, Player player, Player opponent) {
        List<String> field = new ArrayList<>();
        for (Card c : player.getCardsIn(ZoneType.Battlefield)) {
            field.add(c.getName() + "/" + c.isTapped() + "/" + c.isToken()
                    + (c.isCreature() ? "/" + c.getNetPower() + "/" + c.getNetToughness() : ""));
        }
        Collections.sort(field);
        System.out.println("TRACE " + step + "|" + state(player) + "|" + opponent.getLife()
                + "|" + g.getStack().size() + "|" + String.join(",", field));
    }

    private long runFilterPayments(boolean verbose) {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCards("Plains", 2, ai);
        addCard("Azorius Signet", ai);
        addCard("Plains", foe);
        addCard("Mystic Gate", foe);
        Card troops = addCardToZone("Standing Troops", ai, ZoneType.Hand);
        Card counter = addCardToZone("Counterspell", foe, ZoneType.Hand);
        long start = System.nanoTime();
        if (!cast(troops, ai, null)) throw new AssertionError("Signet payment failed");
        if (verbose) tracePayment("signet-troops", game, ai, foe);
        SpellAbility target = game.getStack().peekAbility();
        if (!cast(counter, foe, sa -> sa.getTargets().add(target))) throw new AssertionError("Gate payment failed");
        if (verbose) trace("filter-counter-paid", game, ai, foe);
        game.getStack().resolveStack();
        long nanos = System.nanoTime() - start;
        if (verbose) trace("filter-counter-resolved", game, ai, foe);
        for (Player p : game.getPlayers()) {
            Card spell = p == ai ? troops : counter;
            if (game.getStack().size() != 0 || !p.getCardsIn(ZoneType.Hand).isEmpty()
                    || p.getCardsIn(ZoneType.Battlefield).size() != (p == ai ? 3 : 2)
                    || p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c -> !c.isTapped())
                    || p.getCardsIn(ZoneType.Graveyard).size() != 1
                    || !p.getCardsIn(ZoneType.Graveyard).getFirst().getName().equals(spell.getName())
                    || p.getManaPool().totalMana() != 0) throw new AssertionError("Unexpected filter board");
        }
        return nanos;
    }
    private void runWrath() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCards("Plains", 4, ai);
        addCard("Black Knight", ai); addCard("Darksteel Myr", ai); addCard("Kitchen Finks", foe);
        Card wrath = addCardToZone("Wrath of God", ai, ZoneType.Hand);
        if (!cast(wrath, ai, null)) throw new AssertionError("Wrath failed");
        game.getStack().resolveStack();
        game.getStack().addAllTriggeredAbilitiesToStack();
        game.getStack().resolveStack();
        game.getStack().addAllTriggeredAbilitiesToStack();
        game.getStack().resolveStack();
        tracePayment("wrath-knight",game,ai,foe);
        tracePayment("wrath-finks",game,foe,ai);
    }

    private void runTargetSearch() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        ai.setTeam(0); foe.setTeam(1);
        ai.setLife(20, null); foe.setLife(3, null);
        fillLibrary(ai, 12); fillLibrary(foe, 12);
        addCards("Mountain", 2, ai);
        Card bears = addCard("Grizzly Bears", foe);
        Card bolt = addCardToZone("Lightning Bolt", ai, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, ai);
        game.getAction().checkStateEffects(true);
        SpellAbility sa = bolt.getFirstSpellAbility();
        sa.setActivatingPlayer(ai);
        var cfg = forge.ai.simulation.FlatMonteCarloPicker.Config.fromProfile(((PlayerControllerAi) ai.getController()).getAi(),ai);
        cfg.considerHolding = false; cfg.targetVariants = 2;
        var r = forge.ai.simulation.FlatMonteCarloPicker.choose(ai,List.of(sa),cfg,
            play -> forge.ai.simulation.FlatMonteCarloPicker.applyTarget(play,bears));
        if (r.target != foe || !r.reason.equals("wins")) throw new AssertionError("No lethal alternate target");
        System.out.println("TRACE lethal-target|" + r.choice.getHostCard().getName() + "|opponent|" + r.reason);
        tracePayment("target-search-original", game, ai, foe);
        if (!cast(bolt,ai,play -> play.getTargets().add(foe))) throw new AssertionError("Bolt payment failed");
        tracePayment("target-search-paid",game,ai,foe);
    }

    private void runColorPayments() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCards("Mountain", 5, ai);
        Card dragon = addCardToZone("Rapacious Dragon", ai, ZoneType.Hand);
        Card helix = addCardToZone("Lightning Helix", ai, ZoneType.Hand);
        if (!cast(dragon, ai, null)) throw new AssertionError("Dragon failed");
        game.getStack().resolveStack();
        game.getStack().addAllTriggeredAbilitiesToStack();
        tracePayment("dragon-entered", game, ai, opponent);
        game.getStack().resolveStack();
        tracePayment("two-treasures", game, ai, opponent);
        if (!cast(helix, ai, sa -> sa.getTargets().add(opponent))) throw new AssertionError("Treasure payment failed");
        tracePayment("treasures-spent", game, ai, opponent);
        game.getStack().resolveStack();
        tracePayment("treasure-helix", game, ai, opponent);

        game = initAndCreateGame();
        ai = game.getPlayers().get(1);
        Player other = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCards("Savannah Lions", 3, ai);
        Card soul = addCardToZone("Martyr's Soul", ai, ZoneType.Hand);
        if (!cast(soul, ai, null)) throw new AssertionError("Convoke payment failed");
        tracePayment("convoked", game, ai, other);
        game.getStack().resolveStack();
        game.getStack().addAllTriggeredAbilitiesToStack();
        tracePayment("soul-entered", game, ai, other);
        game.getStack().resolveStack();
        tracePayment("soul-counters", game, ai, other);
    }

    private void runTwoOrColorPayments() {
        for (int white = 0; white <= 3; white++) {
            Game game = initAndCreateGame();
            Player ai = game.getPlayers().get(1), other = game.getPlayers().get(0);
            for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
            addCards("Plains", white, ai);
            addCards("Island", 6 - 2 * white, ai);
            Card procession = addCardToZone("Spectral Procession", ai, ZoneType.Hand);
            if (!cast(procession, ai, null)) throw new AssertionError("Spectral Procession failed with " + white + " Plains");
            tracePayment("procession-paid-" + white, game, ai, other);
            game.getStack().resolveStack();
            tracePayment("procession-resolved-" + white, game, ai, other);
        }
    }

    private void runImprovisePayment() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCards("Bonesplitter", 5, ai);
        addCard("Island", ai);
        addCard("Forest", ai);
        Card inventor = addCardToZone("Bastion Inventor", ai, ZoneType.Hand);
        Card growth = addCardToZone("Giant Growth", ai, ZoneType.Hand);
        Card shock = addCardToZone("Shock", foe, ZoneType.Hand);
        if (!cast(inventor, ai, null)) throw new AssertionError("Improvise payment failed");
        tracePayment("improvised", game, ai, foe);
        game.getStack().resolveStack();
        Card onField = ai.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Bastion Inventor")).findFirst().orElseThrow();
        SpellAbility opposing = shock.getFirstSpellAbility();
        opposing.setActivatingPlayer(foe);
        if (opposing.canTarget(onField)) throw new AssertionError("Hexproof permitted an opposing spell");
        if (!cast(growth, ai, sa -> sa.getTargets().add(onField))) throw new AssertionError("Friendly pump failed");
        game.getStack().resolveStack();
        tracePayment("hexproof-friendly-pump", game, ai, foe);
    }

    private long runSacrificeSequence(boolean colored, boolean verbose) {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCard(colored ? "Phyrexian Altar" : "Ashnod's Altar", ai);
        addTokens("b_2_2_zombie", colored ? 3 : 2, ai);
        Card spell = addCardToZone(colored ? "Centaur Courser" : "Darksteel Myr", ai, ZoneType.Hand);
        Card follow = colored ? null : addCardToZone("Bonesplitter", ai, ZoneType.Hand);
        long start = System.nanoTime();
        if (!cast(spell, ai, null)) throw new AssertionError("Altar payment failed for " + spell);
        if (verbose) tracePayment("altar-paid-" + colored, game, ai, opponent);
        if (verbose) System.out.println("TRACE altar-pool-" + colored + "|" + ai.getManaPool().totalMana()
                + "|" + ai.getManaPool().getAmountOfColor((byte) forge.card.mana.ManaAtom.COLORLESS));
        game.getStack().resolveStack();
        if (verbose) tracePayment("altar-resolved-" + colored, game, ai, opponent);
        if (follow != null) {
            if (!cast(follow, ai, null)) throw new AssertionError("Cannot spend floating mana");
            game.getStack().resolveStack();
            if (verbose) tracePayment("altar-remainder-spent", game, ai, opponent);
        }
        long elapsed = System.nanoTime() - start;
        if (ai.getManaPool().totalMana() != 0 || !ai.getCardsIn(ZoneType.Hand).isEmpty()
                || !ai.getCardsIn(ZoneType.Graveyard).isEmpty() || game.getStack().size() != 0
                || !ai.getCardsIn(ZoneType.Battlefield).contains(spell)
                || follow != null && !ai.getCardsIn(ZoneType.Battlefield).contains(follow)
                || ai.getCardsIn(ZoneType.Battlefield).size() != (colored ? 2 : 3)) {
            throw new AssertionError("Unexpected final Altar board");
        }
        return elapsed;
    }

    private void runPersistPayment() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        for (String name : new String[]{"Ashnod's Altar", "Serra Angel", "Kitchen Finks", "Wastes"}) {
            addCard(name, ai).setSickness(false);
        }
        Card myr = addCardToZone("Darksteel Myr", ai, ZoneType.Hand);
        if (!cast(myr, ai, null)) throw new AssertionError("Persist payment failed");
        game.getStack().addAllTriggeredAbilitiesToStack();
        tracePayment("persist-payment", game, ai, foe);
        game.getStack().resolveStack();
        game.getStack().addAllTriggeredAbilitiesToStack();
        tracePayment("persist-return", game, ai, foe);
        game.getStack().resolveStack();
        tracePayment("persist-life", game, ai, foe);
        game.getStack().resolveStack();
        tracePayment("persist-myr", game, ai, foe);
    }

    private void runDeckRepair() {
        var prints = forge.StaticData.instance().getCommonCards();
        for (int green : new int[]{3, 7}) {
            var deck = new forge.deck.Deck("Mana repair");
            var main = deck.getMain();
            main.add(prints.getCard("Island", "MIR"), 12);
            main.add(prints.getUniqueByName("Brainstorm"), 4);
            main.add(prints.getUniqueByName("Explore"), green);
            int before = forge.deck.DeckManaBase.availableColors(main);
            var dead = forge.deck.DeckManaBase.uncastable(main).get(0).getName();
            int changed = forge.deck.DeckManaBase.fix(deck);
            var side = deck.get(forge.deck.DeckSection.Sideboard);
            int moved = side == null ? 0 : side.countByName("Explore");
            int forests = main.count(prints.getCard("Forest", "MIR"));
            System.out.println("TRACE deck-repair-" + green + "|" + before + "|" + dead + "|" + changed
                    + "|" + forge.deck.DeckManaBase.availableColors(main) + "|" + main.countAll()
                    + "|" + main.countByName("Explore") + "|" + moved + "|" + forests);
        }
    }

    private void runStorm(boolean drain) {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        ai.setTeam(0); foe.setTeam(1);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCard("Swamp",ai); addCard("Mountain",ai);
        addCard("Mountain",foe);
        Card ritual = addCardToZone("Dark Ritual",ai,ZoneType.Hand);
        Card grape = addCardToZone(drain ? "Tendrils of Agony" : "Grapeshot",ai,ZoneType.Hand);
        Card shock = addCardToZone("Shock",foe,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,ai);
        if (!cast(ritual,ai,null)) throw new AssertionError("ritual");
        game.getStack().resolveStack();
        if (!drain) System.out.println("TRACE ritual-mana|" + ai.getManaPool().totalMana());
        if (!cast(shock,foe,sa -> sa.getTargets().add(ai))) throw new AssertionError("shock");
        game.getStack().resolveStack();
        if (!cast(grape,ai,sa -> sa.getTargets().add(foe))) throw new AssertionError("grapeshot");
        game.getStack().addAllTriggeredAbilitiesToStack();
        trace(drain ? "tendrils-trigger" : "storm-trigger",game,ai,foe);
        game.getStack().resolveStack();
        trace(drain ? "tendrils-copies" : "storm-copies",game,ai,foe);
        if (drain) {
            game.getStack().resolveStack();
            trace("tendrils-first-copy",game,ai,foe);
        }
        while (game.getStack().size() > 0) game.getStack().resolveStack();
        trace(drain ? "tendrils-resolved" : "storm-damage",game,ai,foe);
    }

    private void runGraveyardTurn() {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        for (Player side:game.getPlayers()) {side.setLife(20,null);fillLibrary(side,4);}
        addCards("Swamp",4,p);
        Card will=addCardToZone("Yawgmoth's Will",p,ZoneType.Hand);
        Card ritual=addCardToZone("Dark Ritual",p,ZoneType.Graveyard);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        finishSpyAction(game);
        for (int i=0;i<4;i++) {
            if (i==0 && !cast(will,p,null) || i==2 && !cast(ritual,p,null)) throw new AssertionError("graveyard turn cast " + i);
            if (i==1 || i==3) {game.getStack().resolveStack();finishSpyAction(game);}
            System.out.println("TRACE graveyard-turn-"+i+"|"+state(p)+"|"+names(p.getCardsIn(ZoneType.Exile))+"|"+p.getManaPool().totalMana()+"|"+game.getStack().size());
        }
    }

    private void runBeseech(boolean bargain) {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        p.setLife(20,null);q.setLife(20,null);fillLibrary(q,4);
        addCards("Swamp",4,p);addCard("Bonesplitter",p);
        Card search=addCardToZone("Beseech the Mirror",p,ZoneType.Hand);
        addCardToZone("Grizzly Bears",p,ZoneType.Library);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        finishSpyAction(game);
        SpellAbility cast=search.getFirstSpellAbility();cast.setActivatingPlayer(p);
        if (bargain) {
            var options=forge.game.GameActionUtil.getOptionalCostValues(cast).stream().filter(o -> o.getType()==forge.game.spellability.OptionalCost.Bargain).toList();
            if(options.size()!=1) throw new AssertionError("missing bargain");
            cast=forge.game.GameActionUtil.addOptionalCosts(cast,options);
        }
        if (!((PlayerControllerAi)p.getController()).playWithRollback(cast,null)) throw new AssertionError("Beseech payment");
        for (int i=0;i<(bargain?3:2);i++) {
            if(i>0) {game.getStack().resolveStack();finishSpyAction(game);}
            System.out.println("TRACE beseech-"+bargain+"-"+i+"|"+state(p)+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+names(p.getCardsIn(ZoneType.Exile))+"|"+names(game.getCardsIn(ZoneType.Stack)));
        }
    }

    private void runParadox() {
        Game game=initAndCreateGame(); Player p=game.getPlayers().get(1),q=game.getPlayers().get(0);
        for (Player side:game.getPlayers()) {side.setLife(20,null);fillLibrary(side,8);}
        addCards("Island",4,p);addCard("Island",q);
        Card bear=addCard("Grizzly Bears",p), bones=addCard("Bonesplitter",p), horn=addCard("Ornithopter",p);
        Card outcome=addCardToZone("Paradoxical Outcome",p,ZoneType.Hand), bounce=addCardToZone("Unsummon",q,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);finishSpyAction(game);
        if(!cast(outcome,p,sa->{sa.resetTargets();for(Card c:List.of(bear,bones,horn)) sa.getTargets().add(c);})) throw new AssertionError("Paradoxical Outcome");
        for(int i=0;i<4;i++) {
            if(i==1 && !cast(bounce,q,sa->sa.getTargets().add(bear)))throw new AssertionError("Unsummon");
            if(i>=2){game.getStack().resolveStack();finishSpyAction(game);}
            System.out.println("TRACE paradox-"+i+"|"+state(p)+"|"+state(q)+"|"+p.getCardsIn(ZoneType.Library).size()+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+names(game.getCardsIn(ZoneType.Stack)));
        }
    }

    private void runVault() {
        Game game=initAndCreateGame();Player p=game.getPlayers().get(1),q=game.getPlayers().get(0);
        for(Player side:game.getPlayers()){side.setLife(20,null);fillLibrary(side,6);}
        addCards("Island",3,p);Card key=addCard("Manifold Key",p),v=addCardToZone("Time Vault",p,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);finishSpyAction(game);
        if(!cast(v,p,null))throw new AssertionError("Vault cast");
        for(int i=0;i<6;i++) {
            if(i==1 || i==3 || i==5){game.getStack().resolveStack();finishSpyAction(game);}
            if(i==1)v=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals("Time Vault")).findFirst().orElseThrow();
            if(i==2 || i==4){
                Card host=i==2?key:v;var api=i==2?forge.game.ability.ApiType.Untap:forge.game.ability.ApiType.AddTurn;
                SpellAbility ab=host.getSpellAbilities().stream().filter(a->a.getApi()==api).findFirst().orElseThrow();ab.setActivatingPlayer(p);
                final Card target=v;
                if(!((PlayerControllerAi)p.getController()).playWithRollback(ab,i==2?sa->sa.getTargets().add(target):null))throw new AssertionError("Vault activation "+i);
            }
            System.out.println("TRACE vault-turn-"+i+"|"+state(p)+"|"+(v.isInPlay()&&v.isTapped())+"|"+key.isTapped()+"|"+game.getPhaseHandler().getExtraTurnForPlayer(p)+"|"+game.getStack().size());
        }
    }

    private void runRing() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1);
        p.setLife(20, null);
        fillLibrary(p, 6);
        addCards("Island", 4, p);
        Card ring = addCardToZone("The One Ring", p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        finishSpyAction(game);
        if (!cast(ring, p, null)) throw new AssertionError("Ring cast");
        for (int i = 0; i < 5; i++) {
            if (i == 1 || i == 2 || i == 4) {
                game.getStack().resolveStack();
                finishSpyAction(game);
            }
            if (i == 1) ring = p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("The One Ring")).findFirst().orElseThrow();
            if (i == 3) {
                SpellAbility draw = ring.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.PutCounter).findFirst().orElseThrow();
                draw.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(draw, null)) throw new AssertionError("Ring draw");
            }
            System.out.println("TRACE ring-" + i + "|" + state(p) + "|" + ring.getCounters(forge.game.card.CounterEnumType.BURDEN)
                + "|" + p.hasKeyword("Protection from everything") + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size());
        }
    }

    private void runTinker() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1);
        p.setLife(20, null);
        fillLibrary(p, 6);
        addCardToZone("Time Vault", p, ZoneType.Library);
        addCards("Island", 3, p);
        addCard("Manifold Key", p);
        addCard("Mishra's Bauble", p);
        Card tinker = addCardToZone("Tinker", p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        finishSpyAction(game);
        if (!cast(tinker, p, null)) throw new AssertionError("Tinker cast");
        for (int i = 0; i < 2; i++) {
            if (i == 1) { game.getStack().resolveStack(); finishSpyAction(game); }
            System.out.println("TRACE tinker-" + i + "|" + state(p) + "|" + names(p.getCardsIn(ZoneType.Battlefield)) +
                "|" + p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size());
        }
    }
    private void runSlowtrip() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        for (Player side : game.getPlayers()) { side.setLife(20, null); fillLibrary(side, 6); }
        Card bauble = addCard("Mishra's Bauble", p);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        finishSpyAction(game);
        SpellAbility peek = bauble.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.PeekAndReveal).findFirst().orElseThrow();
        peek.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(peek, sa -> sa.getTargets().add(q))) throw new AssertionError("Bauble peek");
        for (int i = 0; i < 4; i++) {
            if (i == 2) {
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, q, 2);
                game.getCleanup().executeUntil();
                game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase, forge.game.ability.AbilityKey.mapFromPlayer(q), false);
                finishSpyAction(game);
            }
            if (i == 1 || i == 3) { game.getStack().resolveStack(); finishSpyAction(game); }
            System.out.println("TRACE bauble-" + i + "|" + state(p) + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size());
        }
    }
    private void runWelder() {
        for (boolean response : new boolean[]{false, true}) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1);
            p.setLife(20, null); fillLibrary(p, 6);
            Card welder = addCard("Goblin Welder", p), spare = addCard("Mishra's Bauble", p);
            Card vault = addCardToZone("Time Vault", p, ZoneType.Graveyard);
            welder.setSickness(false);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            finishSpyAction(game);
            SpellAbility ab = welder.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.Pump).findFirst().orElseThrow();
            ab.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ab, sa -> {
                sa.getTargets().add(spare); sa.getSubAbility().getTargets().add(vault);
            })) throw new AssertionError("Welder targets");
            int count = response ? 4 : 2;
            for (int i = 0; i < count; i++) {
                if (response && i == 1) {
                    SpellAbility peek = spare.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.PeekAndReveal).findFirst().orElseThrow();
                    peek.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(peek,sa -> sa.getTargets().add(p))) throw new AssertionError("Bauble response");
                } else if (i > 0) {
                    game.getStack().resolveStack(); finishSpyAction(game);
                }
                System.out.println("TRACE weld-" + response + "-" + i + "|" + state(p) + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + game.getStack().size());
            }
        }
    }
    private void runOath() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setLife(20, null); q.setLife(20, null);
        for (int i=0;i<3;i++) addCardToZone("Island",p,ZoneType.Library);
        addCardToZone("Atraxa, Grand Unifier",p,ZoneType.Library);
        for (int i=0;i<10;i++) addCardToZone("Island",p,ZoneType.Library);
        addCard("Oath of Druids",p); addCard("Grizzly Bears",q);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP,p);
        game.getTriggerHandler().resetActiveTriggers();
        game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,forge.game.ability.AbilityKey.mapFromPlayer(p), false);
        finishSpyAction(game);
        for (int i=0;i<3;i++) {
            if (i>0) {game.getStack().resolveStack();finishSpyAction(game);}
            System.out.println("TRACE oath-" + i + "|" + state(p) + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size());
        }
    }
    private void runRaker() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setLife(20, null); q.setLife(10, null); fillLibrary(p, 14); fillLibrary(q, 4);
        addCard("Mountain",p);addCard("Mystic Forge",p);addCard("Glaring Fleshraker",p);
        Card top = addCard("Sensei's Divining Top",p);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        finishSpyAction(game);
        SpellAbility draw=top.getSpellAbilities().stream().filter(sa -> sa.getApi()==forge.game.ability.ApiType.Draw).findFirst().orElseThrow();
        draw.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(draw,null)) throw new AssertionError("Top draw");
        for (int i=0;i<6;i++) {
            if (i==2) {
                SpellAbility castTop = forge.ai.ComputerUtilAbility.getSpellAbilities(forge.ai.ComputerUtilAbility.getAvailableCards(game,p),p)
                    .stream().filter(sa -> sa.isSpell() && sa.getHostCard().isInZone(ZoneType.Library) && sa.getHostCard().getName().equals("Sensei's Divining Top")).findFirst().orElseThrow();
                castTop.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(castTop,null)) throw new AssertionError("Top cast from library");
                finishSpyAction(game);
            } else if (i>0) {game.getStack().resolveStack();finishSpyAction(game);}
            int spawn=0;
            for(Card c:p.getCardsIn(ZoneType.Battlefield)) if(c.isToken() && c.getType().hasSubtype("Spawn")) spawn++;
            System.out.println("TRACE raker-" + i + "|" + state(p) + "|" + q.getLife() + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + p.getCardsIn(ZoneType.Library).get(0).getName() + "|" + spawn + "|" + game.getStack().size());
        }
    }
    private void runCauldron() {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        p.setLife(20,null);q.setLife(20,null);fillLibrary(p,6);fillLibrary(q,6);
        Card cauldron=addCard("Agatha's Soul Cauldron",p),bear=addCard("Grizzly Bears",p);
        Card pinger=addCardToZone("Prodigal Pyromancer",q,ZoneType.Graveyard);
        bear.setSickness(false);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        finishSpyAction(game);
        SpellAbility exile=cauldron.getSpellAbilities().stream().filter(sa -> sa.getApi()==forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
        exile.setActivatingPlayer(p);
        if(!((PlayerControllerAi)p.getController()).playWithRollback(exile,sa -> sa.getTargets().add(pinger)))throw new AssertionError("Cauldron exile");
        for(int i=0;i<5;i++){
            if(i==3){
                SpellAbility ping=bear.getSpellAbilities().stream().filter(sa -> sa.getApi()==forge.game.ability.ApiType.DealDamage).findFirst().orElseThrow();
                ping.setActivatingPlayer(p);
                if(!((PlayerControllerAi)p.getController()).playWithRollback(ping,sa -> sa.getTargets().add(q)))throw new AssertionError("granted ping");
            }else if(i>0){game.getStack().resolveStack();finishSpyAction(game);}
            System.out.println("TRACE cauldron-"+i+"|"+state(p)+"|"+state(q)+"|"+q.getCardsIn(ZoneType.Exile).size()+"|"+bear.getCounters(forge.game.card.CounterEnumType.P1P1)+"|"+bear.getSpellAbilities().stream().anyMatch(sa -> sa.getApi()==forge.game.ability.ApiType.DealDamage)+"|"+game.getStack().size());
        }
    }
    private void runPhasing() {
        Game game = initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        addCard("Island",p); addCard("Mountain",q);
        Card bear=addCard("Grizzly Bears",p);
        Card keeper=addCard("Breezekeeper",p);
        Card bolt=addCardToZone("Lightning Bolt",q,ZoneType.Hand);
        Card slip=addCardToZone("Slip Out the Back",p,ZoneType.Hand);
        for (Player side:game.getPlayers()) fillLibrary(side,5);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        finishSpyAction(game);
        if (!cast(bolt,q,sa -> sa.getTargets().add(bear)) || !cast(slip,p,sa -> sa.getTargets().add(bear))) {
            throw new AssertionError("could not put both spells on the stack");
        }
        for (int i=0;i<6;i++) {
            if (i==1 || i==2) {game.getStack().resolveStack();finishSpyAction(game);}
            if (i==3 || i==4 || i==5) {
                forge.game.phase.Untap.doPhasing(i==3 ? q : p);
                finishSpyAction(game);
            }
            System.out.println("TRACE phased-"+i+"|"+bear.isPhasedOut()+"|"+keeper.isPhasedOut()
                    +"|"+bear.getCounters(forge.game.card.CounterEnumType.P1P1)+"|"+game.getStack().size()
                    +"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(q.getCardsIn(ZoneType.Graveyard)));
        }
    }

    private void runPhasingSafety() {
        for (boolean wide : new boolean[] {true, false}) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1);
            addCards(wide ? "Plains" : "Swamp", wide ? 4 : 3, p);
            List<Card> creatures = new java.util.ArrayList<>();
            creatures.add(addCard("Shivan Dragon", p));
            if (wide) {
                creatures.add(addCard("Serra Angel", p));
                creatures.add(addCard("Runeclaw Bear", p));
                for (Card c : creatures) c.setTapped(true);
            }
            Card spell = addCardToZone(wide ? "Clever Concealment" : "Oubliette", p, ZoneType.Hand);
            moveToMain2(game, p);
            SpellAbility ability = spell.getFirstSpellAbility();
            ability.setActivatingPlayer(p);
            if (wide) for (Card c : creatures) ability.getTargets().add(c);
            boolean safe = forge.ai.simulation.OnePlaySafetyChecker.isAcceptable(p, ability);
            ability.resetTargets();
            for (int i=0; i<(wide ? 2 : 4); i++) {
                if (i==1) {
                    if (!cast(spell,p,sa -> { if (wide) for (Card c : creatures) sa.getTargets().add(c); })) throw new AssertionError("phasing cast");
                    game.getStack().resolveStack(); finishSpyAction(game);
                } else if (i==2) {game.getStack().resolveStack();finishSpyAction(game);}
                else if (i==3) {
                    Card host = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Oubliette")).findFirst().orElseThrow();
                    game.getAction().moveToHand(host, null);finishSpyAction(game);
                }
                var score = new forge.ai.simulation.GameStateEvaluator().getScoreForGameState(game,p);
                System.out.println("TRACE safety-phase-"+wide+"-"+i+"|"+safe+"|"+score.value+"/"+score.availableValue
                    +"|"+creatures.stream().filter(Card::isPhasedOut).count()+"|"+creatures.get(0).isTapped()+"|"+game.getStack().size()
                    +"|"+names(p.getCardsIn(ZoneType.Command))+"|"+names(p.getCardsIn(ZoneType.Exile)));
            }
        }
    }

    private void runWheelSafety() {
        for (int setup=0; setup<3; setup++) {
            Game game = initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            addCards("Mountain",6,p);
            Card wheel=addCardToZone("Wheel of Fortune",p,ZoneType.Hand);
            fillLibrary(p,20); fillLibrary(q,20);
            addCardToZone("Xyris, the Writhing Storm",q, setup==0 ? ZoneType.Command : ZoneType.Battlefield);
            if (setup==2) {addCard("Impact Tremors",q);addCard("Suture Priest",p);}
            moveToMain2(game,p);
            SpellAbility ability=wheel.getFirstSpellAbility();ability.setActivatingPlayer(p);
            boolean safe=forge.ai.simulation.OnePlaySafetyChecker.isAcceptable(p,ability);
            if (!cast(wheel,p,sa -> {})) throw new AssertionError("wheel cast");
            for (int step=0; ; step++) {
                long snakes=q.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
                System.out.println("TRACE wheel-safety-"+setup+"-"+step+"|"+safe+"|"+p.getLife()+"/"+q.getLife()+"|"
                    +p.getCardsIn(ZoneType.Hand).size()+"/"+q.getCardsIn(ZoneType.Hand).size()+"|"+snakes+"|"+game.getStack().size());
                if (game.getStack().isEmpty()) break;
                if (step>40) throw new AssertionError("wheel stack did not drain");
                game.getStack().resolveStack(); finishSpyAction(game);
            }
        }
    }

    private void runMadness() {
        for (String payoff : List.of("Basking Rootwalla", "Arrogant Wurm")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            addCards("Forest",3,p);
            Card mongrel = addCard("Wild Mongrel",p);
            addCardToZone(payoff,p,ZoneType.Hand);
            for (String name : List.of("Basking Rootwalla", "Basking Rootwalla", "Arrogant Wurm", "Wild Mongrel", "Wild Mongrel", "Aquamoeba"))
                addCardToZone(name,p,ZoneType.Library);
            fillLibrary(p,8); fillLibrary(q,8);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.END_OF_TURN,q,5);
            finishSpyAction(game);
            SpellAbility pump = mongrel.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility()
                && sa.getApi() == forge.game.ability.ApiType.Pump).findFirst().orElseThrow();
            pump.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(pump, null)) throw new AssertionError("madness discard");
            finishSpyAction(game);
            for (int step=0; ; step++) {
                long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
                System.out.println("TRACE madness-"+payoff+"-"+step+"|"+names(p.getCardsIn(ZoneType.Hand))
                    +"|"+names(p.getCardsIn(ZoneType.Exile))+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"
                    +names(p.getCardsIn(ZoneType.Battlefield))+"|"+tapped+"|"+mongrel.getNetPower()+"/"+mongrel.getNetToughness()
                    +"|"+game.getStack().size()+"/"+names(game.getCardsIn(ZoneType.Stack)));
                if (game.getStack().isEmpty()) break;
                if (step>=6) throw new AssertionError("madness stack did not drain");
                game.getStack().resolveStack(); finishSpyAction(game);
            }
        }
    }

    private void runDividedDamage() {
        for (int mode=0; mode<3; mode++) {
            Game game=initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            addCards("Mountain",4,p); addCard("Island",q);
            Card bear=addCard("Grizzly Bears",q);
            Card spell=addCardToZone("Violent Eruption",p,ZoneType.Hand);
            Card bounce=addCardToZone("Unsummon",q,ZoneType.Hand);
            moveToMain2(game,p);
            final boolean zero=mode==2;
            if (!cast(spell,p,sa -> {
                sa.resetTargets();
                if (!zero) {
                    sa.getTargets().add(bear); sa.addDividedAllocation(bear,2);
                    sa.getTargets().add(q); sa.addDividedAllocation(q,2);
                }
            })) throw new AssertionError("division cast");
            for (int step=0; ; step++) {
                System.out.println("TRACE divided-"+mode+"-"+step+"|"+state(p)+"|"+state(q)+"|"
                    +names(q.getCardsIn(ZoneType.Battlefield))+"|"+game.getStack().size());
                if (game.getStack().isEmpty()) break;
                if (step>=4) throw new AssertionError("division did not resolve");
                if (step==0 && mode==1) {
                    if (!cast(bounce,q,sa -> sa.getTargets().add(bear))) throw new AssertionError("Unsummon");
                } else game.getStack().resolveStack();
                finishSpyAction(game);
            }
        }
    }

    private void runSimulationPicker() {
        for (int mode=0; mode<5; mode++) {
            Game game=initAndCreateGame();
            Player ai=game.getPlayers().get(1), opponent=game.getPlayers().get(0);
            if (mode<3) {
                addCardToZone("Mountain",ai,mode==2?ZoneType.Hand:ZoneType.Battlefield);
                addCardToZone("Shock",ai,ZoneType.Hand);
                addCard("Runeclaw Bear",opponent);
                opponent.setLife(mode==0?2:20,null);
            } else if (mode==3) {
                addCards("Island",2,ai); addCards("Forest",3,ai);
                addCardToZone("Tatyova, Benthic Druid",ai,ZoneType.Hand);
                addCardToZone("Forest",ai,ZoneType.Hand); addCardToZone("Forest",ai,ZoneType.Library);
            } else {
                for (int i=0;i<3;i++) addCardToZone("Island", ai, ZoneType.Hand);
            }
            game.getPhaseHandler().devModeSet(mode==2 || mode==3 ? forge.game.phase.PhaseType.MAIN1 : forge.game.phase.PhaseType.MAIN2, ai,5);
            finishSpyAction(game);
            forge.ai.simulation.SpellAbilityPicker picker=new forge.ai.simulation.SpellAbilityPicker(ai);
            SpellAbility chosen=picker.chooseSpellAbilityToPlay(null);
            if (chosen==null) throw new AssertionError("missing simulation plan");
            String target=chosen.getTargetCard()!=null ? chosen.getTargetCard().getName()
                : chosen.getTargets().getFirstTargetedPlayer()==opponent?"opponent":"none";
            forge.ai.simulation.GameStateEvaluator.Score result=picker.getPlan().getFinalScore();
            System.out.println("TRACE spell-plan-"+mode+"|"+chosen.getHostCard().getName()+"|"+target+"|"
                +picker.getPlan().getDecisions().size()+"|"+result.value+"/"+result.availableValue);
        }
    }

    private void runModalPlans() {
        for (int i=0;i<4;i++) {
            Game game=initAndCreateGame();
            Player ai=game.getPlayers().get(1), foe=game.getPlayers().get(0);
            if (i<2) {for (String name:new String[]{"Plains","Island","Swamp"}) addCard(name,ai);}
            else addCards("Mountain",4,ai);
            addCardToZone(i<2?"Dromar's Charm":"Fiery Confluence",ai,ZoneType.Hand);
            if (i!=1) addCard("Runeclaw Bear",foe);
            foe.setLife(i==3?6:20,null);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2,ai,5);
            finishSpyAction(game);
            forge.ai.simulation.SpellAbilityPicker picker=new forge.ai.simulation.SpellAbilityPicker(ai);
            SpellAbility chosen=picker.chooseSpellAbilityToPlay(null);
            if (chosen==null) throw new AssertionError("missing modal decision");
            var plan=picker.getPlan(); var score=plan.getFinalScore();
            String description = plan.getDecisions().get(0).toString(true).split(" \\(targets: ", 2)[0];
            System.out.println("TRACE modal-plan-"+i+"|"+description+"|"+score.value+"/"+score.availableValue);
        }
    }
    private void runFightPlans() {
        String[] spells = {"Decisive Denial", "Temur Charm", "Drown in the Loch"};
        for (int i = 0; i < spells.length; i++) {
            Game game = initAndCreateGame();
            Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
            addCard("Island", ai);
            addCard(i == 2 ? "Swamp" : "Forest", ai);
            if (i == 1) addCard("Mountain", ai);
            Card spell = addCardToZone(spells[i], ai, ZoneType.Hand);
            Card mine = i == 0 ? addCard("Runeclaw Bear", ai) : null;
            Card other = i == 0 ? addCard("Flying Men", foe) : null;
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, ai, 5);
            finishSpyAction(game);
            var picker = new forge.ai.simulation.SpellAbilityPicker(ai);
            SpellAbility action = picker.chooseSpellAbilityToPlay(null);
            System.out.println("TRACE fight-plan-" + i + "|" + picker.getNumSimulations() + "|"
                + (action == null ? "pass" : action.getHostCard().getName()));
            if (i == 0) {
                SpellAbility base = spell.getFirstSpellAbility();
                base.setActivatingPlayer(ai);
                var options = new ArrayList<>(List.of(forge.game.ability.effects.CharmEffect.makePossibleOptions(base).get(0)));
                base.setChosenList(options);
                forge.game.ability.effects.CharmEffect.chainAbilities(base, options);
                base.getSubAbility().getTargets().add(mine);
                base.getSubAbility().getSubAbility().getTargets().add(other);
                var sim = new forge.ai.simulation.GameSimulator(game, ai);
                sim.simulateSpellAbility(base);
                Player a = (Player)sim.getGameCopier().find(ai), b = (Player)sim.getGameCopier().find(foe);
                System.out.println("TRACE fight-result|" + state(a) + "|" + state(b) + "|"
                    + a.getCreaturesInPlay().get(0).getDamage() + "|" + names(b.getCreaturesInPlay()));
            }
        }
    }
    private void runLibraryMana() {
        for (String name : new String[]{"Millikin", "Manakin and Millikin", "Darkwater Egg", "Charmed Pendant", "Selvala, Explorer Returned"}) {
            boolean egg = name.endsWith("Egg");
            for (int countered = 0; countered < 2; countered++) {
                Game game = initAndCreateGame();
                Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
                if (egg) addCards("Forest", 2, p);
                Card host = addCard(name, p);
                host.setSickness(false);
                addCardToZone(name.equals("Charmed Pendant") ? "Cryptic Command" : "Forest", p, ZoneType.Library);
                if (name.startsWith("Selvala,")) addCardToZone("Shock", q, ZoneType.Library);
                addCard("Island", q);
                Card stifle = addCardToZone("Stifle", q, ZoneType.Hand);
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, p, 5);
                finishSpyAction(game);
                SpellAbility ab = host.getSpellAbilities().stream()
                    .filter(a -> a.isActivatedAbility() && !a.getAllManaParts().isEmpty()).findFirst().orElseThrow();
                ab.setActivatingPlayer(p);
                if (ab.isManaAbility() || !((PlayerControllerAi)p.getController()).playWithRollback(ab, null))
                    throw new AssertionError(name);
                for (int step = 0; step < 2; step++) {
                    if (step == 1) {
                        SpellAbility target = game.getStack().peekAbility();
                        if (countered == 1 && !cast(stifle, q, sa -> sa.getTargets().add(target)))
                            throw new AssertionError("Stifle on " + name);
                        game.getStack().resolveStack();
                        finishSpyAction(game);
                    }
                    var pool = p.getManaPool();
                    System.out.println("TRACE library-mana-" + name + "-" + countered + "-" + step + "|"
                        + state(p) + "|" + names(p.getCardsIn(ZoneType.Library)) + "|" + game.getStack().size() + "|"
                        + pool.totalMana() + "/" + pool.getAmountOfColor(forge.card.MagicColor.BLUE)
                        + "/" + pool.getAmountOfColor(forge.card.MagicColor.BLACK) + "|" + state(q));
                }
            }
        }
    }
    private void runLifeDependentPower() {
        for (int i = 0; i < 2; i++) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(6, null);
            Card first = addCard(i == 0 ? "Child of Night" : "Death's Shadow", p);
            Card second = addCard(i == 0 ? "Death's Shadow" : "Child of Night", p);
            Card shadow = i == 0 ? second : first;
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS, p);
            finishSpyAction(game);
            var combat = new forge.game.combat.Combat(p);
            game.getPhaseHandler().setCombat(combat);
            for (Card attacker : List.of(first,second)) {
                combat.addAttacker(attacker,q); combat.setBlocked(attacker,false);
            }
            for (int step = 0; step < 2; step++) {
                if (step == 1) {
                    game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
                    combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(game);
                }
                System.out.println("TRACE life-power-" + i + "-" + step + "|" + p.getLife() + "/" + q.getLife() + "|" + shadow.getNetPower() + "/" + shadow.getNetToughness());
            }
        }
    }
    private void runBloodghast() {
        for (int mode=0; mode<3; mode++) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            addCardToZone("Bloodghast",p,ZoneType.Graveyard);
            Card land = addCardToZone("Swamp",p,ZoneType.Hand);
            addCard("Island",q);
            Card stifle = addCardToZone("Stifle",q,ZoneType.Hand);
            q.setLife(mode==1?11:10,null);
            moveToMain2(game,p);
            p.playLand(land,null); finishSpyAction(game);
            for (int step=0; step<2; step++) {
                if (step==1) {
                    var ability=game.getStack().peekAbility();
                    if (mode==2 && !cast(stifle,q,sa->sa.getTargets().add(ability))) throw new AssertionError("Stifle");
                    game.getStack().resolveStack(); finishSpyAction(game);
                }
                Card body=p.getCreaturesInPlay().stream().findFirst().orElse(null);
                String haste=body==null?"none":String.valueOf(body.hasKeyword(forge.game.keyword.Keyword.HASTE));
                System.out.println("TRACE bloodghast-"+mode+"-"+step+"|"+state(p)+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+haste+"|"+game.getStack().size());
            }
        }
    }
    private void runPackRat() {
        for (boolean bounce : List.of(false,true)) {
            Game g=initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            Card rat=addCard("Pack Rat",p);
            addCards("Swamp",4,p);
            Card vault=addCard("Mutavault",p);
            addCardToZone("Forest",p,ZoneType.Hand);
            addCard("Island",q);
            Card response=bounce ? addCardToZone("Unsummon",q,ZoneType.Hand) : null;
            moveToMain2(g,p);
            for (int step=0;step<5;step++) {
                if (step==1 || step==2) {
                    Card source=step==1 ? vault : rat;
                    SpellAbility ability=source.getSpellAbilities().stream().filter(sa->sa.isActivatedAbility() && !sa.isManaAbility()).findFirst().orElseThrow();
                    ability.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError("payment for "+source);
                    if (step==1) g.getStack().resolveStack();
                    finishSpyAction(g);
                }
                if(step==3 && bounce) {
                    if(!cast(response,q,sa->sa.getTargets().add(rat))) throw new AssertionError("bounce Rat");
                    g.getStack().resolveStack(); finishSpyAction(g);
                }
                if(step==4){g.getStack().resolveStack();finishSpyAction(g);}
                String rats=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals("Pack Rat")).map(c->Integer.toString(c.getNetPower())).sorted().collect(java.util.stream.Collectors.joining(","));
                System.out.println("TRACE pack-rat-"+bounce+"-"+step+"|"+g.getStack().size()+"|"+rats+"|"+p.getCreaturesInPlay().stream().filter(Card::isToken).count()+"|"+names(p.getCardsIn(ZoneType.Hand))+"|"+names(p.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }

    private void runAnimationLayers() {
        for(String scenario : List.of("limb-before","limb-after","moon-after","moon-before")){
            Game g=initAndCreateGame();
            Player p=g.getPlayers().get(1);
            addCards("Plains",3,p);addCard("Forest",p);addCard("Mountain",p);
            Card vault=addCard("Mutavault",p);
            String name=scenario.startsWith("limb") ? "Life and Limb" : "Blood Moon";
            Card enchant=scenario.endsWith("before") ? addCard(name,p) : addCardToZone(name,p,ZoneType.Hand);
            moveToMain2(g,p);
            for(int step=0;step<4;step++){
                if(step==1 && !scenario.equals("moon-before")){
                    SpellAbility a=vault.getSpellAbilities().stream().filter(sa->sa.getApi()==forge.game.ability.ApiType.Animate).findFirst().orElseThrow();
                    a.setActivatingPlayer(p);
                    if(!((PlayerControllerAi)p.getController()).playWithRollback(a,null)) throw new AssertionError("animate under "+name);
                    g.getStack().resolveStack(); finishSpyAction(g);
                }
                if(step==2 && scenario.endsWith("after")){
                    if(!cast(enchant,p,null)) throw new AssertionError("cast "+name);
                    g.getStack().resolveStack(); finishSpyAction(g);
                }
                if(step==3){g.getEndOfTurn().executeUntil();g.getCleanup().executeUntil();finishSpyAction(g);}
                String stats=vault.isCreature()? vault.getNetPower()+"/"+vault.getNetToughness():"-";
                boolean ability=vault.getSpellAbilities().stream().anyMatch(sa->sa.getApi()==forge.game.ability.ApiType.Animate);
                System.out.println("TRACE anim-layer-"+scenario+"-"+step+"|"+stats+"|"+vault.getColor().getColor()+"|"+vault.getType().hasSubtype("Forest")+"|"+vault.getType().hasCreatureType("Saproling")+"|"+vault.getType().hasSubtype("Mountain")+"|"+ability);
            }
        }
    }
    private void runTimedAbilities() {
        for (String scenario : List.of("vault", "wildwood", "inkmoth", "counter", "crew", "saddle", "station", "partial", "pump", "return", "pump-return")) {
            String name = switch (scenario) {
                case "wildwood" -> "Stirring Wildwood";
                case "inkmoth" -> "Inkmoth Nexus";
                case "crew" -> "Smuggler's Copter";
                case "saddle" -> "Bridled Bighorn";
                case "station", "partial", "pump", "return", "pump-return" -> "Wurmwall Sweeper";
                default -> "Mutavault";
            };
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            for (String land : List.of("Forest","Plains","Island")) addCard(land,p);
            Card helper = addCard(scenario.equals("station") ? "Craw Wurm" : "Grizzly Bears", p);
            Card body = addCard(name,p);
            addCard("Island",q);
            Card response = switch (scenario) {
                case "counter" -> addCardToZone("Stifle",q,ZoneType.Hand);
                case "pump", "pump-return" -> addCardToZone("Giant Growth",p,ZoneType.Hand);
                case "return" -> addCardToZone("Unsummon",q,ZoneType.Hand);
                default -> null;
            };
            Card bounce = scenario.equals("pump-return") ? addCardToZone("Unsummon",q,ZoneType.Hand) : null;
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            finishSpyAction(g);
            for (int step=0; step<4; step++) {
                if (step==1) {
                    SpellAbility action = body.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility() && !sa.isManaAbility()).findFirst().orElseThrow();
                    action.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(action,null)) throw new AssertionError("payment " + scenario);
                    finishSpyAction(g);
                }
                if (step==2 && response!=null) {
                    SpellAbility target = g.getStack().peekAbility();
                    boolean played = scenario.equals("counter") ? cast(response,q,sa->sa.getTargets().add(target))
                            : cast(response,scenario.startsWith("pump") ? p : q,sa->sa.getTargets().add(helper));
                    if (!played) throw new AssertionError("response " + scenario);
                    g.getStack().resolveStack(); finishSpyAction(g);
                    if (bounce!=null) {
                        if (!cast(bounce,q,sa->sa.getTargets().add(helper))) throw new AssertionError("return station payment");
                        g.getStack().resolveStack(); finishSpyAction(g);
                    }
                }
                if (step==3 && !g.getStack().isEmpty()) { g.getStack().resolveStack(); finishSpyAction(g); }
                String stats = body.isCreature() ? body.getNetPower()+"/"+body.getNetToughness() : "-";
                boolean tapped = p.getCardsIn(ZoneType.Battlefield).contains(helper) && helper.isTapped();
                System.out.println("TRACE timed-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+stats+"|"+body.isLand()+"|"+body.getType().hasCreatureType("Zombie")+"|"+body.hasKeyword(forge.game.keyword.Keyword.FLYING)+"|"+body.hasKeyword(forge.game.keyword.Keyword.REACH)+"|"+body.getColor().getColor()+"|"+body.getCounters(forge.game.card.CounterEnumType.CHARGE)+"|"+body.isSaddled()+"|"+tapped);
            }
        }
    }
    private void runMorph() {
        for (String scenario : List.of("angel", "counter", "bounce", "mega", "ripper", "stifle", "fathom", "raptor", "cutthroat","bane","trumpeter","volcanist")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            String name = switch (scenario) {
                case "mega" -> "Ojutai Interceptor";
                case "ripper", "stifle" -> "Ruthless Ripper";
                case "fathom" -> "Fathom Seer";
                case "raptor" -> "Putrid Raptor";
                case "cutthroat" -> "Zombie Cutthroat";
                case "bane" -> "Bane of the Living";
                case "trumpeter" -> "Warbreak Trumpeter";
                case "volcanist" -> "Skirk Volcanist";
                default -> "Exalted Angel";
            };
            String land=switch(scenario) {
                case "mega","fathom" -> "Island";
                case "bane" -> "Swamp";
                case "trumpeter","volcanist" -> "Mountain";
                default -> "Plains";
            };
            if (scenario.equals("volcanist")) {
                addCards("Plains",3,p);
                for (int i=0;i<2;i++) addCard("Mountain",p).setTapped(true);
            } else {
                addCards(land,scenario.equals("trumpeter") ? 8 : 7,p);
            }
            if (scenario.equals("bane")) addCard("Grizzly Bears",q);
            if (scenario.equals("volcanist")) addCard("Hill Giant",q);
            addCards("Island",2,q);
            Card creature=addCardToZone(name,p,ZoneType.Hand);
            if (name.equals("Ruthless Ripper")) addCardToZone("Doom Blade",p,ZoneType.Hand);
            if (scenario.equals("raptor")) addCardToZone("Scathe Zombies",p,ZoneType.Hand);
            if (scenario.equals("fathom")) for (int i=0;i<2;i++) addCardToZone("Forest",p,ZoneType.Library);
            String answer = switch (scenario) {
                case "counter" -> "Counterspell";
                case "bounce" -> "Unsummon";
                case "stifle" -> "Stifle";
                default -> null;
            };
            Card response = answer == null ? null : addCardToZone(answer,q,ZoneType.Hand);
            moveToMain2(g,p);
            SpellAbility down=creature.getSpellAbilities().stream().filter(SpellAbility::isCastFaceDown).findFirst().orElseThrow();
            down.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(down,null)) throw new AssertionError("cast morph");
            for (int step=0;step<4;step++) {
                if (step==1) {
                    if (scenario.equals("counter")) {
                        SpellAbility spell=g.getStack().peekAbility();
                        if (!cast(response,q,sa->sa.getTargets().add(spell))) throw new AssertionError(answer);
                    }
                    g.getStack().resolveStack(); finishSpyAction(g);
                }
                if (step==2 && !scenario.equals("counter")) {
                    Card body=p.getCreaturesInPlay().getFirst();
                    if (scenario.equals("bounce")) {
                        if (!cast(response,q,sa->sa.getTargets().add(body))) throw new AssertionError(answer);
                        g.getStack().resolveStack();
                    } else {
                        SpellAbility up=body.getAllPossibleAbilities(p,false).stream().filter(SpellAbility::isTurnFaceUp).findFirst().orElseThrow();
                        up.setActivatingPlayer(p);
                        if(scenario.equals("bane") || scenario.equals("trumpeter")) up.setXManaCostPaid(2);
                        if (!((PlayerControllerAi)p.getController()).playWithRollback(up,null)) throw new AssertionError("turn face up");
                    }
                    finishSpyAction(g);
                }
                if (step==3 && !g.getStack().isEmpty()) {
                    if (scenario.equals("stifle")) {
                        SpellAbility ability=g.getStack().peekAbility();
                        if (!cast(response,q,sa->sa.getTargets().add(ability))) throw new AssertionError(answer);
                    }
                    g.getStack().resolveStack();finishSpyAction(g);
                }
                Card card = step == 0 ? g.getStack().peekAbility().getHostCard() : p.getCreaturesInPlay().stream().findFirst().orElse(null);
                String stats = card == null ? "-" : card.getName()+"/"+card.isFaceDown()+"/"+card.getCMC()+"/"+card.getColor().getColor()+"/"+card.getNetPower()+"/"+card.getNetToughness()+"/"+card.getCounters(forge.game.card.CounterEnumType.P1P1);
                System.out.println("TRACE morph-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+stats+"|"+names(p.getCardsIn(ZoneType.Hand))+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count()+"|"+p.getLife()+"|"+q.getLife()+"|"+p.getCreaturesInPlay().stream().filter(Card::isToken).count()+"|"+names(q.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }
    private void runMorphLibrary(){
        for(String name:List.of("Exalted Angel","Zoetic Cavern")){
            for(boolean permission:List.of(false,true)){
                Game g=initAndCreateGame();
                Player p=g.getPlayers().get(1);
                addCards("Plains",3,p);
                if(permission) addCard("Mystic Forge",p);
                Card top=addCardToZone(name,p,ZoneType.Library);
                moveToMain2(g,p);
                SpellAbility down=top.getAllPossibleAbilities(p,true).stream().filter(SpellAbility::isCastFaceDown).findFirst().orElse(null);
                if(down!=null){
                    down.setActivatingPlayer(p);
                    if(!((PlayerControllerAi)p.getController()).playWithRollback(down,null)) throw new AssertionError("cast from library");
                    g.getStack().resolveStack();finishSpyAction(g);
                }
                System.out.println("TRACE morph-top-"+name+"-"+permission+"|"+(down!=null)+"|"+p.getCardsIn(ZoneType.Library).size()+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isFaceDown).count());
            }
        }
    }
    private void runDraftRankings() {
        List<List<String>> names = List.of(
            List.of("Makindi Patrol","Hero of Goma Fada","Altar's Reap","Plains"),
            List.of("Goblin King","Blood Moon","Mons's Goblin Raiders","Goblin King","Birchlore Rangers","Gallows at Willow Hill","Savannah Lions"),
            List.of("Galvanoth","Lightning Bolt","Lightning Bolt","Forest","Island","Fire // Ice","Plains","Wastes")
        );
        List<String> sets = List.of("BFZ","7ED","APC");
        var db = forge.model.FModel.getMagicDb().getCommonCards();
        for (int scenario=0; scenario<names.size(); scenario++) {
            List<forge.item.PaperCard> cards = new ArrayList<>();
            for (String name : names.get(scenario)) {
                var base = db.getCard(name);
                cards.add(new forge.item.PaperCard(base.getRules(),sets.get(scenario),forge.card.CardRarity.Common));
            }
            var scores = forge.gamemodes.limited.CardRanker.getScores(cards);
            for (int i=0; i<cards.size(); i++) {
                double raw = forge.gamemodes.limited.CardRanker.getRawScore(cards.get(i));
                System.out.printf(java.util.Locale.ROOT,"TRACE draft-card-%d-%d|%.6f|%.6f%n",scenario,i,raw,scores.get(i).getKey());
            }
            for (boolean canAdd : List.of(false,true)) {
                var ranked = forge.gamemodes.limited.CardRanker.rankCardsInPack(cards,cards.subList(0,2),forge.card.ColorSet.fromMask(8),canAdd);
                String ordered = ranked.stream().map(forge.item.PaperCard::getName).collect(java.util.stream.Collectors.joining(";"));
                System.out.println("TRACE draft-pack-"+scenario+"-"+canAdd+"|"+ordered);
            }
        }
    }

    private void runPlayerAbilities() {
        for (String scenario : List.of("drain","drain-return","discard","discard-counter","discard-self")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            boolean drain = scenario.startsWith("drain");
            addCards(drain ? "Swamp" : "Plains", drain ? 2 : 3,p);
            Card source = addCard(drain ? "Acolyte of Xathrid" : "Disrupting Scepter",p);
            source.setSickness(false);
            addCardToZone("Forest",q,ZoneType.Hand);
            addCardToZone("Plains",p,ZoneType.Hand);
            if (scenario.endsWith("return") || scenario.endsWith("counter")) addCard("Island",q);
            Card response = scenario.endsWith("return") ? addCardToZone("Unsummon",q,ZoneType.Hand) :
                scenario.endsWith("counter") ? addCardToZone("Stifle",q,ZoneType.Hand) : null;
            moveToMain2(g,p);
            for (int step=0;step<4;step++) {
                if (step==1) {
                    SpellAbility action=source.getSpellAbilities().stream().filter(sa->sa.isActivatedAbility()&&!sa.isManaAbility()).findFirst().orElseThrow();
                    action.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(action,sa->sa.getTargets().add(scenario.endsWith("self") ? p : q))) throw new AssertionError("activate "+source);
                    finishSpyAction(g);
                }
                if (step==2 && response!=null) {
                    SpellAbility ability=g.getStack().peekAbility();
                    if (!cast(response,q,sa->{if (scenario.endsWith("return"))sa.getTargets().add(source);else sa.getTargets().add(ability);})) throw new AssertionError("answer "+source);
                    g.getStack().resolveStack(); finishSpyAction(g);
                }
                if (step==3 && !g.getStack().isEmpty()) {g.getStack().resolveStack();finishSpyAction(g);}
                System.out.println("TRACE player-ability-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+state(p)+"|"+state(q));
            }
        }
    }

    private void runGraveyardAbilities() {
        for (String scenario : List.of("unearth", "unearth-counter", "unearth-exile", "unearth-return", "unearth-delay", "embalm", "embalm-counter", "embalm-double", "eternalize")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            boolean unearth = scenario.startsWith("unearth");
            String name = unearth ? "Dregscape Zombie" : scenario.startsWith("embalm") ? "Sacred Cat" : "Adorned Pouncer";
            addCards(unearth ? "Swamp" : "Plains",5,p);
            if (scenario.endsWith("double")) addCard("Doubling Season",p);
            Card card = addCardToZone(name,p,ZoneType.Graveyard);
            addCard("Island",q);
            Card response = scenario.endsWith("counter") || scenario.endsWith("delay") ? addCardToZone("Stifle",q,ZoneType.Hand) :
                scenario.endsWith("return") ? addCardToZone("Unsummon",q,ZoneType.Hand) : null;
            moveToMain2(g,p);
            for (int step = 0; step < 7; step++) {
                if (step == 1) {
                    SpellAbility ability = card.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility() && !sa.isManaAbility()).findFirst().orElseThrow();
                    ability.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError("activate "+name);
                    finishSpyAction(g);
                }
                if ((step == 2 && scenario.endsWith("counter")) || (step == 5 && scenario.endsWith("delay"))) {
                    SpellAbility target = g.getStack().peekAbility();
                    if (!cast(response,q,sa -> sa.getTargets().add(target))) throw new AssertionError("counter "+scenario);
                }
                if (step == 2 && scenario.endsWith("exile")) {
                    g.getAction().exile(card,null,forge.game.ability.AbilityKey.newMap());
                    finishSpyAction(g);
                }
                if (step == 3 || step == 6) {
                    while (!g.getStack().isEmpty()) { g.getStack().resolveStack(); finishSpyAction(g); }
                }
                if (step == 4 && scenario.endsWith("return")) {
                    Card zombie = p.getCreaturesInPlay().getFirst();
                    if (!cast(response,q,sa -> sa.getTargets().add(zombie))) throw new AssertionError("return unearthed creature");
                    g.getStack().resolveStack(); finishSpyAction(g);
                }
                if (step == 4 && unearth) {
                    g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.END_OF_TURN,p);
                    g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,forge.game.ability.AbilityKey.mapFromPlayer(p),false);
                    finishSpyAction(g);
                }
                List<String> bodies = new ArrayList<>();
                for (Card c : p.getCreaturesInPlay()) bodies.add(c.getName()+"/"+c.getNetPower()+"/"+c.getNetToughness()+"/"+c.getCMC()+"/"+c.getColor().getColor()+"/"+c.isToken()+"/"+c.getType().hasCreatureType("Zombie")+"/"+c.hasKeyword(forge.game.keyword.Keyword.HASTE));
                Collections.sort(bodies);
                System.out.println("TRACE grave-ability-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+String.join(",",bodies)+"|"+names(p.getCardsIn(ZoneType.Hand))+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(p.getCardsIn(ZoneType.Exile)));
            }
        }
    }

    private void runChannelLands() {
        for (String scenario : List.of("boseiju","indestructible","wastes","counter","gone","otawara","eiganjo","takenuma","sokenzan")) {
            Game g=initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            String name=switch(scenario) {
                case "otawara" -> "Otawara, Soaring City";
                case "eiganjo" -> "Eiganjo, Seat of the Empire";
                case "takenuma" -> "Takenuma, Abandoned Mire";
                case "sokenzan" -> "Sokenzan, Crucible of Defiance";
                default -> "Boseiju, Who Endures";
            };
            String land=switch(scenario) { case "otawara"->"Island"; case "eiganjo"->"Plains";case "takenuma"->"Swamp";case "sokenzan"->"Mountain";default->"Forest";};
            addCards(land,4,p);
            addCard("Isamaru, Hound of Konda",p);
            Card host=addCardToZone(name,p,ZoneType.Hand);
            Card target;
            switch(scenario) {
                case "takenuma" -> {
                    addCardToZone("Mountain",p,ZoneType.Library);addCardToZone("Hill Giant",p,ZoneType.Library);addCardToZone("Forest",p,ZoneType.Library);
                    target=null;
                }
                case "sokenzan" -> { addCard("Doubling Season",p);target=null; }
                case "otawara" -> target=addCard("Juggernaut",p);
                case "eiganjo" -> target=addCard("Hill Giant",q);
                default -> {
                    target=addCard(scenario.equals("indestructible")?"Darksteel Citadel":"Mutavault",q);
                    addCardToZone(scenario.equals("wastes")?"Wastes":"Tropical Island",q,ZoneType.Library);
                }
            }
            Card counter=null;
            if(scenario.equals("counter")){addCard("Island",q);counter=addCardToZone("Stifle",q,ZoneType.Hand);}
            if(scenario.equals("eiganjo")) {
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,q);
                var combat=new forge.game.combat.Combat(q);g.getPhaseHandler().setCombat(combat);
                combat.addAttacker(target,p);target.setTapped(true);
            } else g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            finishSpyAction(g);
            for(int step=0;step<4;step++){
                if(step==1) {
                    SpellAbility sa=host.getSpellAbilities().stream().filter(a->a.isActivatedAbility() && a.getRestrictions().getZone()==ZoneType.Hand).findFirst().orElseThrow();
                    sa.setActivatingPlayer(p);
                    if(!((PlayerControllerAi)p.getController()).playWithRollback(sa,target==null?null:a->a.getTargets().add(target))) throw new AssertionError("channel "+scenario);
                }
                if(step==2 && counter!=null) {
                    SpellAbility channel=g.getStack().peekAbility();
                    if(!cast(counter,q,sa->sa.getTargets().add(channel)))throw new AssertionError("counter channel");
                } else if(step==2 && scenario.equals("gone")) {g.getAction().moveToHand(target,null);finishSpyAction(g);}
                if(step==3) while(!g.getStack().isEmpty()) {g.getStack().resolveStack();finishSpyAction(g);}
                long haste=p.getCreaturesInPlay().stream().filter(c->c.hasKeyword(forge.game.keyword.Keyword.HASTE)).count();
                System.out.println("TRACE channel-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+state(p)+"|"+state(q)+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+names(q.getCardsIn(ZoneType.Battlefield))+"|"+p.getCardsIn(ZoneType.Library).size()+"/"+q.getCardsIn(ZoneType.Library).size()+"|"+haste);
            }
        }
    }

    private void runForeignGraveyards() {
        for (String mode :
                List.of(
                        "flashback",
                        "counter-flashback",
                        "counter-trance",
                        "land",
                        "land-no-grant",
                        "will",
                        "plunder")) {
            foreignGraveyardSequence(mode, true);
        }
    }

    private long foreignGraveyardSequence(String mode, boolean record) {
        boolean land = mode.startsWith("land"),
                plunder = mode.equals("plunder"),
                will = mode.equals("will");
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(0);
        q.setTeam(1);
        p.setLife(20, null);
        q.setLife(20, null);
        addCards(plunder ? "Island" : "Mountain", 7, p);
        addCards("Island", 2, q);
        if (mode.equals("land")) addCard("Crucible of Worlds", p);
        if (will) {
            addCard("Swamp", p);
            addCard("Forest", p);
        }
        Card spell =
                addCardToZone(plunder ? "Memory Plunder" : "Shaman's Trance", p, ZoneType.Hand);
        Card yawgmoth = will ? addCardToZone("Yawgmoth's Will", p, ZoneType.Hand) : null;
        Card counter =
                mode.startsWith("counter") ? addCardToZone("Counterspell", q, ZoneType.Hand) : null;
        String name =
                land
                        ? "Plains"
                        : plunder ? "Volcanic Hammer" : will ? "Grizzly Bears" : "Geistflame";
        Card prize = addCardToZone(name, q, ZoneType.Graveyard);
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
        finishSpyAction(g);
        long started = System.nanoTime();
        for (int step = 0; step < 7; step++) {
            boolean acted = true;
            if (step == 1) {
                if (!cast(spell, p, plunder ? sa -> sa.getTargets().add(prize) : null))
                    throw new AssertionError(mode);
            } else if (step == 2) {
                if (mode.equals("counter-trance")) {
                    var target = g.getStack().peekAbility();
                    if (!cast(counter, q, sa -> sa.getTargets().add(target)))
                        throw new AssertionError(mode);
                }
                g.getStack().resolveStack();
            } else if (step == 3 && land) {
                boolean allowed = p.canPlayLand(prize, false, null);
                if (allowed != mode.equals("land")) throw new AssertionError("land grant " + mode);
                if (allowed) p.playLand(prize, null);
            } else if (step == 3 && will) {
                if (!cast(yawgmoth, p, null)) throw new AssertionError(mode);
                g.getStack().resolveStack();
            } else if (step == 3 && !plunder || step == 4 && will) {
                var granted =
                        prize.getAllPossibleAbilities(p, false).stream()
                                .filter(sa -> will ? sa.getMayPlay() != null : sa.isFlashback())
                                .findFirst();
                if (granted.isPresent()) {
                    var ability = granted.get();
                    ability.setActivatingPlayer(p);
                    if (!((PlayerControllerAi) p.getController())
                            .playWithRollback(ability, will ? null : sa -> sa.getTargets().add(q)))
                        throw new AssertionError("foreign cast " + mode);
                } else if (!mode.equals("counter-trance"))
                    throw new AssertionError("missing graveyard grant " + mode);
            } else if (step == 4 && mode.equals("counter-flashback")) {
                var target = g.getStack().peekAbility();
                if (!cast(counter, q, sa -> sa.getTargets().add(target)))
                    throw new AssertionError(mode);
            } else if (step >= 5 && !g.getStack().isEmpty()) {
                g.getStack().resolveStack();
            } else {
                acted = false;
            }
            if (acted) finishSpyAction(g);
            if (!record) continue;
            boolean onBoard =
                    p.getCardsIn(ZoneType.Battlefield).stream()
                            .anyMatch(c -> c.getName().equals(name) && c.getOwner() == q);
            System.out.println(
                    "TRACE foreign-yard-"
                            + mode
                            + "-"
                            + step
                            + "|"
                            + state(p)
                            + "|"
                            + state(q)
                            + "|"
                            + g.getStack().size()
                            + "|"
                            + names(g.getCardsIn(ZoneType.Stack))
                            + "|"
                            + names(p.getCardsIn(ZoneType.Exile))
                            + "|"
                            + names(q.getCardsIn(ZoneType.Exile))
                            + "|"
                            + onBoard);
        }
        long elapsed = System.nanoTime() - started;
        if (mode.equals("flashback")
                && !(p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count() == 7
                        && q.getLife() == 19
                        && q.getCardsIn(ZoneType.Exile).size() == 1
                        && q.getCardsIn(ZoneType.Exile).getFirst().getName().equals("Geistflame")
                        && g.getStack().isEmpty())) {
            throw new AssertionError("foreign flashback did not reach the expected state");
        }
        return elapsed;
    }

    private void runBetrayal() {
        for (String mode :
                List.of("returned", "stifled", "last-instant", "used", "countered", "colorless")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0);
            q.setTeam(1);
            p.setLife(20, null);
            q.setLife(20, null);
            addCards("Island", 2, p);
            addCard("Swamp", p);
            Card betrayal = addCardToZone("Mnemonic Betrayal", p, ZoneType.Hand);
            addCardToZone("Lightning Bolt", q, ZoneType.Graveyard);
            if (!mode.equals("used") && !mode.equals("colorless"))
                addCardToZone("Forest", q, ZoneType.Graveyard);
            Card response = null;
            if (mode.equals("stifled") || mode.equals("countered")) {
                addCards("Island", mode.equals("stifled") ? 1 : 2, q);
                response =
                        addCardToZone(
                                mode.equals("stifled") ? "Stifle" : "Counterspell",
                                q,
                                ZoneType.Hand);
            }
            if (mode.equals("colorless")) addCard("Void Mirror", q);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
            for (int step = 0; step < 9; step++) {
                if (step == 1 && !cast(betrayal, p, null))
                    throw new AssertionError("Mnemonic Betrayal");
                if (step == 2) {
                    if (mode.equals("countered")) {
                        var target = g.getStack().peekAbility();
                        if (!cast(response, q, sa -> sa.getTargets().add(target)))
                            throw new AssertionError("counter");
                    }
                    g.getStack().resolveStack();
                    finishSpyAction(g);
                    if (!mode.equals("countered"))
                        addCard(mode.equals("colorless") ? "Wastes" : "Island", p);
                }
                if (step == 3 && (mode.equals("used") || mode.equals("colorless"))
                        || step == 6 && mode.equals("last-instant")) {
                    Card bolt =
                            q.getCardsIn(ZoneType.Exile).stream()
                                    .filter(c -> c.getName().equals("Lightning Bolt"))
                                    .findFirst()
                                    .orElseThrow();
                    var play =
                            bolt.getAllPossibleAbilities(p, false).stream()
                                    .filter(sa -> sa.getMayPlay() != null)
                                    .findFirst()
                                    .orElseThrow();
                    play.setActivatingPlayer(p);
                    if (!((PlayerControllerAi) p.getController())
                            .playWithRollback(play, sa -> sa.getTargets().add(q)))
                        throw new AssertionError("failed to cast exiled Bolt " + mode);
                }
                if (step == 5) {
                    g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.END_OF_TURN, p);
                    g.getTriggerHandler()
                            .runTrigger(
                                    forge.game.trigger.TriggerType.Phase,
                                    forge.game.ability.AbilityKey.mapFromPlayer(p),
                                    false);
                }
                if (step == 6 && mode.equals("stifled")) {
                    var target = g.getStack().peekAbility();
                    if (!cast(response, q, sa -> sa.getTargets().add(target)))
                        throw new AssertionError("stifle");
                }
                if ((step == 4 || step >= 7) && !g.getStack().isEmpty())
                    g.getStack().resolveStack();
                finishSpyAction(g);
                long grants =
                        q.getCardsIn(ZoneType.Exile).stream()
                                .filter(c -> !c.mayPlay(p).isEmpty())
                                .count();
                System.out.println(
                        "TRACE betrayal-"
                                + mode
                                + "-"
                                + step
                                + "|"
                                + state(p)
                                + "|"
                                + state(q)
                                + "|"
                                + names(p.getCardsIn(ZoneType.Exile))
                                + "|"
                                + names(q.getCardsIn(ZoneType.Exile))
                                + "|"
                                + g.getStack().size()
                                + "|"
                                + names(g.getCardsIn(ZoneType.Stack))
                                + "|"
                                + grants);
            }
            if (mode.equals("stifled")) {
                g.getEndOfTurn().executeUntil();
                g.getCleanup().executeUntil();
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, q, 6);
                finishSpyAction(g);
                long grants =
                        q.getCardsIn(ZoneType.Exile).stream()
                                .filter(c -> !c.mayPlay(p).isEmpty())
                                .count();
                System.out.println(
                        "TRACE betrayal-after-cleanup|"
                                + names(q.getCardsIn(ZoneType.Exile))
                                + "|"
                                + grants);
            }
        }
    }

    private void runBetrayalPayments() {
        for (String[] fixture :
                List.of(
                        new String[] {"Glaring Fleshraker", "Island"},
                        new String[] {"Icehide Golem", "Island"},
                        new String[] {"Icehide Golem", "Snow-Covered Island"})) {
            String name = fixture[0], mana = fixture[1];
            for (boolean foreign : List.of(false, true)) {
                Game g = initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(0);
                q.setTeam(1);
                p.setLife(20, null);
                q.setLife(20, null);
                addCards("Island", 2, p);
                addCard("Swamp", p);
                Card betrayal = addCardToZone("Mnemonic Betrayal", p, ZoneType.Hand);
                Card own = addCardToZone(name, p, ZoneType.Hand);
                addCardToZone(name, q, ZoneType.Graveyard);
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
                if (!cast(betrayal, p, null)) throw new AssertionError("Mnemonic Betrayal");
                g.getStack().resolveStack();
                finishSpyAction(g);
                addCards(mana, 3, p);
                finishSpyAction(g);
                SpellAbility action =
                        foreign
                                ? q
                                        .getCardsIn(ZoneType.Exile)
                                        .getFirst()
                                        .getAllPossibleAbilities(p, false)
                                        .stream()
                                        .filter(sa -> sa.getMayPlay() != null)
                                        .findFirst()
                                        .orElseThrow()
                                : own.getFirstSpellAbility();
                action.setActivatingPlayer(p);
                boolean cast =
                        ((PlayerControllerAi) p.getController()).playWithRollback(action, null);
                for (int step = 0; step < 2; step++) {
                    if (step == 1)
                        while (!g.getStack().isEmpty()) {
                            g.getStack().resolveStack();
                            finishSpyAction(g);
                        }
                    var host =
                            p.getCardsIn(ZoneType.Battlefield).stream()
                                    .filter(c -> c.getName().equals(name))
                                    .findFirst();
                    System.out.println(
                            "TRACE granted-payment-"
                                    + name
                                    + "-"
                                    + mana
                                    + "-"
                                    + foreign
                                    + "-"
                                    + step
                                    + "|"
                                    + cast
                                    + "|"
                                    + state(p)
                                    + "|"
                                    + names(q.getCardsIn(ZoneType.Exile))
                                    + "|"
                                    + names(g.getCardsIn(ZoneType.Stack))
                                    + "|"
                                    + host.isPresent()
                                    + "|"
                                    + host.filter(c -> c.getOwner() == q).isPresent());
                }
            }
        }
    }

    private void runForeignMorph() {
        for (String name : List.of("Exalted Angel", "Zoetic Cavern")) {
            for (boolean exiled : List.of(false, true)) {
                Game g = initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(0);
                q.setTeam(1);
                addCards("Island", 4, p);
                addCards("Swamp", 3, p);
                addCards("Mountain", 2, p);
                addCardToZone(name, q, ZoneType.Graveyard);
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
                for (String spell :
                        exiled
                                ? List.of("Mnemonic Betrayal")
                                : List.of("Shaman's Trance", "Yawgmoth's Will")) {
                    if (!cast(addCardToZone(spell, p, ZoneType.Hand), p, null))
                        throw new AssertionError(spell);
                    g.getStack().resolveStack();
                    finishSpyAction(g);
                }
                var zone = exiled ? ZoneType.Exile : ZoneType.Graveyard;
                Card host = q.getCardsIn(zone).getFirst();
                var down =
                        host.getAllPossibleAbilities(p, true).stream()
                                .filter(SpellAbility::isCastFaceDown)
                                .findFirst();
                if (down.isPresent()) {
                    down.get().setActivatingPlayer(p);
                    if (!((PlayerControllerAi) p.getController())
                            .playWithRollback(down.get(), null))
                        throw new AssertionError("foreign morph");
                    g.getStack().resolveStack();
                    finishSpyAction(g);
                }
                boolean theirs =
                        p.getCardsIn(ZoneType.Battlefield).stream()
                                .anyMatch(c -> c.isFaceDown() && c.getOwner() == q);
                System.out.println(
                        "TRACE foreign-morph-"
                                + name
                                + "-"
                                + exiled
                                + "|"
                                + down.isPresent()
                                + "|"
                                + q.getCardsIn(zone).size()
                                + "|"
                                + theirs);
            }
        }
    }

    private void runAlternateMana() {
        for (String mode : List.of("time", "two-time", "zero", "pay-first", "first", "opposing-first", "off-turn", "other-casts")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            boolean time = List.of("time", "two-time", "zero", "pay-first").contains(mode);
            String name = time ? "As Foretold" : "Weftwalking";
            Player controller = mode.equals("opposing-first") ? q : p;
            for (int i = 0; i < (mode.equals("two-time") ? 2 : 1); i++) {
                Card host = addCard(name, controller);
                if (time && !mode.equals("zero"))
                    host.addCounterInternal(forge.game.card.CounterEnumType.TIME, 1, controller, false, new forge.game.GameEntityCounterTable(), null);
            }
            addCards("Mountain", 2, p);
            addCard("Mountain", q);
            Card theirs = addCardToZone("Lightning Bolt", q, ZoneType.Hand);
            for (int i = 0; i < 3; i++) addCardToZone("Lightning Bolt", p, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, mode.equals("off-turn") ? q : p, 5);
            finishSpyAction(g);
            if (mode.equals("other-casts")) {
                if (!cast(theirs, q, sa -> sa.getTargets().add(p))) throw new AssertionError(mode);
                finishStack(g);
            }
            for (int step = 0; step < 3; step++) {
                Card bolt = p.getCardsIn(ZoneType.Hand).getFirst();
                var options = bolt.getAllPossibleAbilities(p, true);
                System.out.println("TRACE alternate-" + mode + "-" + step + "|" + options.size() + "|"
                    + (theirs.isInZone(ZoneType.Hand) ? theirs.getAllPossibleAbilities(p, true).size() : 0)
                    + "|" + p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count()
                    + "|" + p.getLife() + "|" + q.getLife());
                if (step == 2) break;
                var free = options.stream().filter(sa -> sa.getMayPlay() != null).findFirst();
                SpellAbility action = free.isPresent() && !(step == 0 && mode.equals("pay-first"))
                    ? free.get() : bolt.getFirstSpellAbility();
                action.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(action, sa -> sa.getTargets().add(q)))
                    throw new AssertionError(mode);
                finishStack(g);
            }
        }
        for (boolean castEntry : List.of(false, true)) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            addCards("Island", 6, p);
            for (int i = 0; i < 4; i++) addCardToZone("Forest", p, ZoneType.Library);
            for (int i = 0; i < 2; i++) addCardToZone("Forest", p, ZoneType.Hand);
            for (int i = 0; i < 3; i++) addCardToZone("Forest", p, ZoneType.Graveyard);
            addCardToZone("Swamp", q, ZoneType.Graveyard);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p,5);
            Card host = addCardToZone("Weftwalking",p,ZoneType.Hand);
            if (castEntry) {
                if (!cast(host,p,null)) throw new AssertionError("cast Weftwalking");
                g.getStack().resolveStack();
            } else g.getAction().moveToPlay(host, p, null, null);
            finishSpyAction(g);
            for (int step=0; step<2; step++) {
                if (step == 1) finishStack(g);
                System.out.println("TRACE weft-entry-" + castEntry + "-" + step + "|" + g.getStack().size()
                    + "|" + p.getCardsIn(ZoneType.Hand).size() + "|" + p.getCardsIn(ZoneType.Graveyard).size()
                    + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + q.getCardsIn(ZoneType.Graveyard).size());
            }
        }
    }

    private void runDevotionDrain() {
        String merchant = "Gray Merchant of Asphodel", knight = "Black Knight";
        for (String mode : List.of("normal", "alone", "bounce-merchant", "bounce-knight", "stifle", "counterspell")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            addCards("Swamp", 5, p);
            if (!mode.equals("alone")) addCard(knight,p);
            addCards("Island", 2, q);
            String answer = mode.equals("counterspell") ? "Counterspell" : mode.equals("stifle") ? "Stifle" : "Unsummon";
            Card response = addCardToZone(answer, q, ZoneType.Hand);
            Card spell = addCardToZone(merchant, p, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, p, 5);
            if (!cast(spell,p,null)) throw new AssertionError("cast Gray Merchant");
            for (int step = 0; step < 3; step++) {
                if (step == 1) {
                    if (mode.equals("counterspell")) {
                        var target = g.getStack().peekAbility();
                        if (!cast(response,q,sa -> sa.getTargets().add(target))) throw new AssertionError(answer);
                    }
                    g.getStack().resolveStack();
                    finishSpyAction(g);
                }
                if (step == 2) {
                    if (mode.equals("stifle")) {
                        var target = g.getStack().peekAbility();
                        if (!cast(response,q,sa -> sa.getTargets().add(target))) throw new AssertionError(answer);
                    } else if (mode.startsWith("bounce-")) {
                        String name = mode.equals("bounce-merchant") ? merchant : knight;
                        Card target = p.getCreaturesInPlay().stream().filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
                        if (!cast(response,q,sa -> sa.getTargets().add(target))) throw new AssertionError(answer);
                    }
                    finishStack(g);
                }
                System.out.println("TRACE devotion-drain-" + mode + "-" + step + "|" + g.getStack().size()
                    + "|" + p.getLife() + "|" + q.getLife() + "|" + names(p.getCreaturesInPlay()) + "|" + names(p.getCardsIn(ZoneType.Hand))
                    + "|" + names(p.getCardsIn(ZoneType.Graveyard)) + "|" + names(q.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }

    private void runTimeUpkeep() {
        for (String mode : List.of("normal", "double", "prohibited", "countered", "removed")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            Card host = addCard("As Foretold", p);
            if (mode.equals("double")) addCard("Doubling Season", p);
            if (mode.equals("prohibited")) addCard("Solemnity", q);
            addCard("Island", q);
            Card bolt = addCardToZone("Lightning Bolt", p, ZoneType.Hand);
            Card counter = addCardToZone("Stifle", q, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, p, 5);
            g.getTriggerHandler().resetActiveTriggers();
            g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,
                forge.game.ability.AbilityKey.mapFromPlayer(p), false);
            finishSpyAction(g);
            for (int step = 0; step < 2; step++) {
                if (step == 1) {
                    if (mode.equals("removed")) g.getAction().moveToGraveyard(host, null);
                    if (mode.equals("countered")) {
                        var trigger = g.getStack().peekAbility();
                        if (!cast(counter, q, sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
                    }
                    finishStack(g);
                }
                var time = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("As Foretold"))
                    .mapToInt(c -> c.getCounters(forge.game.card.CounterEnumType.TIME)).sum();
                System.out.println("TRACE time-upkeep-" + mode + "-" + step + "|" + g.getStack().size() + "|" + time
                    + "|" + bolt.getAllPossibleAbilities(p,true).size() + "|" + p.getCardsIn(ZoneType.Graveyard).size());
            }
        }
    }

    private void castHeisted(Player p, Player q, boolean printed) {
        var options = q.getCardsIn(ZoneType.Exile).getFirst().getAllPossibleAbilities(p, true);
        var play = options.stream().filter(sa -> !printed && sa.getPayCosts().getTotalMana().isZero())
            .findFirst().orElseGet(() -> options.stream().filter(sa -> !sa.getPayCosts().getTotalMana().isZero()).findFirst().orElseThrow());
        play.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(play,
            sa -> { if (sa.usesTargeting()) sa.getTargets().add(q); })) throw new AssertionError("cast heisted card");
    }

    private long heistSequence() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(0); q.setTeam(1);
        addCard("Island", p);
        for (int i = 0; i < 60; i++) addCardToZone(i % 10 == 0 ? "Lightning Bolt" : "Swamp", q, ZoneType.Library);
        Card host = addCardToZone("Grenzo, Crooked Jailer", p, ZoneType.Hand);
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
        long start = System.nanoTime();
        g.getAction().moveToPlay(host, p, null, null);
        finishSpyAction(g);
        finishStack(g);
        castHeisted(p, q, false);
        finishSpyAction(g);
        finishStack(g);
        long elapsed = System.nanoTime() - start;
        if (q.getLife() != 17 || q.getCardsIn(ZoneType.Library).size() != 59
            || !q.getCardsIn(ZoneType.Exile).isEmpty()
            || p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(Card::isTapped))
            throw new AssertionError("heist benchmark outcome");
        return elapsed;
    }

    private void batchState(String mode, String step, Game g, Player p) {
        List<String> state = new ArrayList<>();
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            String pt = c.isCreature() ? "/" + c.getNetPower() + "/" + c.getNetToughness() : "";
            state.add(c.getName() + "/" + c.isTapped() + "/" + c.getType().hasSubtype("Forest") + pt);
        }
        Collections.sort(state);
        String source = g.getStack().isEmpty() ? "-" : g.getStack().peekAbility().getHostCard().getName();
        System.out.println("TRACE batch-" + mode + "-" + step + "|" + g.getStack().size() + "/" + source
            + "|" + String.join(",",state) + "|" + names(p.getCardsIn(ZoneType.Hand)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)));
    }

    private void runWightLandSearch() {
        Game diagnostic = initAndCreateGame();
        Player ai = diagnostic.getPlayers().get(1);
        for (String name : List.of("Cabal Therapy", "Counterspell", "Lightning Bolt", "Doom Blade", "Unsummon", "Grizzly Bears", "Ancestral Recall", "Divination", "Rampant Growth", "Raise the Alarm", "Holy Strength", "Mishra's Bauble")) {
            Card card = addCardToZone(name, ai, ZoneType.Hand);
            SpellAbility cast = card.getFirstSpellAbility();
            cast.setActivatingPlayer(ai);
            System.out.println("TRACE spell-discovery-" + name + "|" + forge.ai.simulation.FlatMonteCarloPicker.isDiscoverable(cast, false) + "|" + forge.ai.simulation.FlatMonteCarloPicker.isDiscoverable(cast, true));
        }
        for (var phase : List.of(forge.game.phase.PhaseType.MAIN1, forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS, forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS, forge.game.phase.PhaseType.MAIN2)) {
            Game game = initAndCreateGame();
            Player player = game.getPlayers().get(1);
            game.getPhaseHandler().devModeSet(phase, player);
            Card wight = addCard("Wight of the Reliquary", player);
            wight.setSickness(false);
            for (String name : List.of("Griselbrand", "Llanowar Elves", "Elvish Mystic")) addCard(name, player);
            addCardToZone("Forest", player, ZoneType.Library);
            SpellAbility search = wight.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility() && sa.getApi() == forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
            search.setActivatingPlayer(player);
            var controller = (forge.ai.PlayerControllerAi)player.getController();
            System.out.println("TRACE wight-priority-" + phase.name() + "|" + (controller.getAi().canPlaySa(search) == forge.ai.AiPlayDecision.WillPlay));
        }
        for (String mode : List.of("key", "fodder", "key-first", "fodder-first", "win-card", "no-plan", "rituals-only")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1);
            if (mode.equals("rituals-only")) {
                for (int i = 0; i < 12; i++) addCardToZone("Dark Ritual", p, ZoneType.Library);
            } else if (!mode.equals("no-plan")) {
                for (String n : List.of("Vampire Hexmage", "Dark Depths", "Thespian's Stage", "Lightning Bolt", "Dark Ritual"))
                    for (int i = 0; i < 4; i++) addCardToZone(n, p, ZoneType.Library);
            }
            var plan = forge.ai.simulation.DeckPlan.forSetting("auto", p).combos;
            Card host = addCard("Wight of the Reliquary", p);
            List<String> creatures = switch (mode) {
                case "key-first" -> List.of("Vampire Hexmage", "Llanowar Elves");
                case "fodder-first" -> List.of("Llanowar Elves", "Vampire Hexmage");
                case "fodder" -> List.of("Llanowar Elves");
                case "win-card" -> List.of("Griselbrand");
                default -> List.of("Vampire Hexmage");
            };
            for (String n : creatures) addCard(n,p);
            SpellAbility search = host.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility()
                && sa.getApi() == forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
            search.setActivatingPlayer(p);
            System.out.println("TRACE sacrifice-guard-" + mode + "|" + forge.ai.simulation.ComboGuard.problem(p, search, null, plan));
        }
        for (String mode : List.of("fetch", "source-gone", "exile-fodder", "no-land", "stifle")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            for (Player s : g.getPlayers()) s.setLife(20, null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            Card host = addCard("Wight of the Reliquary", p);
            host.setSickness(false);
            addCard("Llanowar Elves", p);
            addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
            addCardToZone("Lightning Bolt", p, ZoneType.Library);
            if (!mode.equals("no-land")) addCardToZone("Roiling Canopy", p, ZoneType.Library);
            addCard("Island", q);
            Card stifle = addCardToZone("Stifle", q, ZoneType.Hand);
            g.getAction().checkStateEffects(true);
            for (String step : List.of("before", "paid", "resolved")) {
                if (step.equals("paid")) {
                    SpellAbility search = host.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility()
                        && sa.getApi() == forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
                    search.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(search, null)) throw new AssertionError(mode);
                    finishSpyAction(g);
                } else if (step.equals("resolved")) {
                    if (mode.equals("source-gone")) g.getAction().moveToHand(host, null);
                    if (mode.equals("exile-fodder")) {
                        Card elves = p.getCardsIn(ZoneType.Graveyard).stream().filter(c -> c.getName().equals("Llanowar Elves")).findFirst().orElseThrow();
                        g.getAction().exile(elves, null, forge.game.ability.AbilityKey.newMap());
                    }
                    if (mode.equals("stifle")) {
                        SpellAbility target = g.getStack().peekAbility();
                        if (!cast(stifle, q, sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
                    }
                    finishSpyAction(g);
                    finishStack(g);
                }
                String pt = host.isInPlay() ? host.getNetPower() + "/" + host.getNetToughness() + "/" + host.isTapped() : "-";
                boolean land = p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c -> c.getName().equals("Roiling Canopy") && c.isTapped());
                System.out.println("TRACE wight-" + mode + "-" + step + "|" + pt + "|" + land + "|" + g.getStack().size()
                    + "|" + names(p.getCardsIn(ZoneType.Library)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }

    private void runRampantGrowth() {
        for (String mode : List.of("basic", "nonbasic-only", "pump", "green-source", "source-gone", "color-restored")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            for (Player s : g.getPlayers()) s.setLife(20, null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            boolean canopy = !List.of("basic","nonbasic-only").contains(mode);
            addCards("Forest", canopy ? 5 : 2, p);
            Card crusader = addCard("Mirran Crusader", p);
            Card host = null;
            if (canopy) {
                host = addCard("Roiling Canopy", p);
                addCard("Yavimaya, Cradle of Growth", p);
            }
            addCardToZone("Hinterland Harbor", p, ZoneType.Library);
            if (!mode.equals("nonbasic-only")) addCardToZone("Snow-Covered Forest", p, ZoneType.Library);
            Card spell = addCardToZone("Rampant Growth", p, ZoneType.Hand);
            g.getAction().checkStateEffects(true);
            if (!cast(spell, p, sa -> {})) throw new AssertionError(mode);
            g.getStack().resolveStack();
            finishSpyAction(g);
            for (String step : List.of("search", "resolved")) {
                if (step.equals("resolved")) {
                    if (List.of("green-source", "source-gone", "color-restored").contains(mode)) {
                        Card limb = g.getAction().moveToPlay(addCardToZone("Life and Limb", q, ZoneType.Hand), q, null, null);
                        finishSpyAction(g);
                        if (mode.equals("source-gone")) g.getAction().moveToGraveyard(host, null);
                        if (mode.equals("color-restored")) g.getAction().moveToGraveyard(limb, null);
                        finishSpyAction(g);
                    }
                    finishStack(g);
                }
                boolean found = p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c -> c.getName().equals("Snow-Covered Forest") && c.isTapped());
                System.out.println("TRACE growth-" + mode + "-" + step + "|" + found + "|" + crusader.getNetPower() + "/" + crusader.getNetToughness()
                    + "|" + g.getStack().size() + "|" + names(p.getCardsIn(ZoneType.Library)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }

    private void runManifest() {
        for (String mode : List.of("ornithopter", "basic", "dryad", "instant", "empty", "double", "short",
                "morph-up", "manifest-up", "bounce", "counter", "fierce", "formless", "wildcall")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2,p);
            addCards("Plains",7,p); addCard("Island",p); addCards("Forest",2,p); addCard("Mountain",p);
            String name = switch (mode) {
                case "double","short" -> "Ethereal Ambush";
                case "fierce" -> "Fierce Invocation";
                case "formless" -> "Formless Nurturing";
                case "wildcall" -> "Wildcall";
                default -> "Soul Summons";
            };
            if (mode.equals("double")) addCardToZone("Plains",p,ZoneType.Library);
            String top = switch (mode) {
                case "basic" -> "Plains";
                case "dryad" -> "Dryad Arbor";
                case "instant" -> "Lightning Bolt";
                case "morph-up", "manifest-up" -> "Sandstorm Charger";
                default -> "Ornithopter";
            };
            if (!mode.equals("empty")) addCardToZone(top,p,ZoneType.Library);
            Card spell = addCardToZone(name,p,ZoneType.Hand);
            if (mode.equals("wildcall")) {
                SpellAbility sa = spell.getFirstSpellAbility();
                sa.setActivatingPlayer(p); sa.setXManaCostPaid(2);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,null)) throw new AssertionError(mode);
            } else if (!cast(spell,p,null)) throw new AssertionError(mode);
            if (mode.equals("counter")) {
                addCards("Island",2,q);
                SpellAbility target = g.getStack().peekAbility();
                if (!cast(addCardToZone("Counterspell",q,ZoneType.Hand),q,sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            finishStack(g);
            for (String step : List.of("entered","after")) {
                if (step.equals("after")) {
                    if (mode.equals("bounce")) g.getAction().moveToHand(p.getCreaturesInPlay().getFirst(), null);
                    else if (List.of("ornithopter","fierce","formless","wildcall","morph-up","manifest-up").contains(mode)) {
                        Card body = p.getCreaturesInPlay().getFirst();
                        SpellAbility action = body.getAllPossibleAbilities(p,false).stream().filter(sa ->
                            mode.equals("morph-up") ? sa.isMorphUp() : sa.isManifestUp()).findFirst().orElseThrow();
                        action.setActivatingPlayer(p);
                        if (!((PlayerControllerAi)p.getController()).playWithRollback(action,null)) throw new AssertionError(mode);
                    }
                    finishSpyAction(g); finishStack(g);
                }
                List<String> bodies = new ArrayList<>();
                for (Card b : p.getCreaturesInPlay()) {
                    boolean canUnmanifest = b.getAllPossibleAbilities(p,false).stream().anyMatch(SpellAbility::isManifestUp);
                    bodies.add(b.getName()+"/"+b.isFaceDown()+"/"+b.isManifested()+"/"+canUnmanifest+"/"+b.getNetPower()+"/"+b.getNetToughness()
                        +"/"+b.getCounters(forge.game.card.CounterEnumType.P1P1)+"/"+b.hasKeyword(forge.game.keyword.Keyword.FLYING));
                }
                Collections.sort(bodies);
                System.out.println("TRACE manifest-"+mode+"-"+step+"|"+String.join(",",bodies)+"|"+names(p.getCardsIn(ZoneType.Hand))
                    +"|"+names(p.getCardsIn(ZoneType.Library))+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+g.getStack().size());
            }
        }
    }

    private void runRealityShift() {
        for (String mode : List.of("opponent", "own", "stolen", "fizzle", "empty")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2,p);
            addCards("Island",2,p); addCard("Swamp",p);
            Player controller = mode.equals("own") || mode.equals("stolen") ? p : q;
            Card victim;
            if (mode.equals("stolen")) {
                Card dead = addCardToZone("Grizzly Bears",q,ZoneType.Graveyard);
                if (!cast(addCardToZone("Reanimate",p,ZoneType.Hand),p,sa -> sa.getTargets().add(dead))) throw new AssertionError(mode);
                finishStack(g);
                victim = p.getCreaturesInPlay().getFirst();
            } else victim = addCard("Grizzly Bears",controller);
            addCardToZone("Island",p,ZoneType.Library);
            if (!mode.equals("empty")) addCardToZone("Ornithopter",q,ZoneType.Library);
            Card shift = addCardToZone("Reality Shift",p,ZoneType.Hand);
            if (!cast(shift,p,sa -> sa.getTargets().add(victim))) throw new AssertionError(mode);
            if (mode.equals("fizzle")) {
                addCard("Island",q);
                if (!cast(addCardToZone("Unsummon",q,ZoneType.Hand),q,sa -> sa.getTargets().add(victim))) throw new AssertionError(mode);
            }
            for (String step : List.of("cast","done")) {
                if (step.equals("done")) finishStack(g);
                StringJoiner sides = new StringJoiner("|");
                for (Player side : List.of(p,q)) sides.add(String.join("/",
                    side.getCreaturesInPlay().stream().map(c -> c.isManifested() ? "manifest" : c.getName()).collect(Collectors.joining(",")),
                    names(side.getCardsIn(ZoneType.Hand)),names(side.getCardsIn(ZoneType.Library)),
                    names(side.getCardsIn(ZoneType.Graveyard)),names(side.getCardsIn(ZoneType.Exile))));
                System.out.println("TRACE shift-"+mode+"-"+step+"|"+sides+"|"+g.getStack().size());
            }
        }
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        Card shift = addCardToZone("Reality Shift",p,ZoneType.Hand);
        for (String name : List.of("Grizzly Bears","Wall of Air","Savannah Lions","Garruk's Companion"))
            addCard(name,q);
        SpellAbility ability = shift.getFirstSpellAbility();
        ability.setActivatingPlayer(p);
        var choices = forge.ai.ComputerUtil.filterAITgts(ability,p,new forge.game.card.CardCollection(q.getCreaturesInPlay()),true);
        System.out.println("TRACE shift-ai|"+choices.stream().map(Card::getName).sorted().collect(Collectors.joining(",")));
    }

    private void runHallOfTriumph() {
        for (String mode : List.of("green","blue","white-tie")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2,p);
            addCards("Plains",3,p);
            List<Card> bodies = List.of(addCard("Runeclaw Bear",p),addCard("Watchwolf",p),
                addCard("Wall of Air",p),addCard("Runeclaw Bear",q));
            for (int i=0;i<5;i++) addCardToZone("Lightning Bolt",q,ZoneType.Library);
            if (mode.equals("white-tie")) addCardToZone("Wrath of God",p,ZoneType.Hand);
            if (mode.equals("blue")) {
                addCardToZone("Counterspell",p,ZoneType.Graveyard);
                addCardToZone("Ancestral Recall",p,ZoneType.Library);
            }
            Card spell = addCardToZone("Hall of Triumph",p,ZoneType.Hand);
            if (!cast(spell,p,null)) throw new AssertionError(mode);
            finishStack(g);
            Card hall = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Hall of Triumph")).findFirst().orElseThrow();
            String choice = hall.getChosenColors().iterator().next().toLowerCase(java.util.Locale.ROOT);
            for (String step : List.of("in","gone")) {
                if (step.equals("gone")) g.getAction().moveToGraveyard(hall,null);
                g.getAction().checkStateEffects(true);
                System.out.println("TRACE hall-"+mode+"-"+step+"|"+choice+"|"+bodies.stream()
                    .map(c -> c.getNetPower()+"/"+c.getNetToughness()).collect(Collectors.joining(",")));
            }
        }
    }

    private void runCombatTokens() {
        for (String mode : List.of("self","growth","trample","blocked","forest","both","opponent","stifle","bounce","doubled","tana","drider")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            boolean forest = List.of("forest","both","opponent").contains(mode);
            String name = mode.equals("tana") ? "Tana, the Bloodsower" : mode.equals("drider") ? "Drider" : "Shroofus Sproutsire";
            Card host = addCard(name,mode.equals("opponent") ? q : p);
            List<Card> attackers = new ArrayList<>();
            if (!forest || mode.equals("both")) attackers.add(host);
            if (forest) {
                attackers.add(addCard("Forest",p));
                addCard("Life and Limb",p);
            }
            if (mode.equals("doubled")) addCard("Parallel Lives",p);
            Card blocker = mode.equals("blocked") ? addCard("Wall of Wood",q) : mode.equals("trample") ? addCard("Grizzly Bears",q) : null;
            boolean answer = mode.equals("stifle") || mode.equals("bounce");
            Card response = null;
            if (answer) {
                addCard("Island",q);
                response = addCardToZone(mode.equals("stifle") ? "Stifle" : "Unsummon",q,ZoneType.Hand);
            }
            g.getAction().checkStateEffects(true);
            if (List.of("growth","trample").contains(mode)) {
                addCard("Forest",p);
                Card pump = addCardToZone("Giant Growth",p,ZoneType.Hand);
                if (!cast(pump,p,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
                finishStack(g);
            }
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,p);
            var combat = new forge.game.combat.Combat(p);
            g.getPhaseHandler().setCombat(combat);
            for (Card attacker : attackers) {combat.addAttacker(attacker,q); attacker.setTapped(true);}
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS,p,false);
            if (blocker != null) combat.addBlocker(host,blocker);
            for (Card attacker : attackers) combat.setBlocked(attacker,blocker != null);
            combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
            combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(g);
            for (String step : List.of("damage","resolved")) {
                if (step.equals("resolved")) {
                    if (mode.equals("stifle")) {
                        SpellAbility target = g.getStack().peekAbility();
                        if (!cast(response,q,sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
                    }
                    if (mode.equals("bounce") && !cast(response,q,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
                    finishStack(g);
                }
                List<String> tokens = new ArrayList<>();
                for (Card c : p.getCardsIn(ZoneType.Battlefield)) if (c.isToken())
                    tokens.add(c.getNetPower() + "/" + c.getNetToughness() + "/" + c.isTapped() + "/" + c.getType().hasSubtype("Saproling"));
                Collections.sort(tokens);
                System.out.println("TRACE combat-token-" + mode + "-" + step + "|" + q.getLife() + "|" + g.getStack().size() + "|" + String.join(",",tokens));
            }
        }
    }

    private void runShockLands() {
        for (String mode : List.of("empty", "elf", "bear", "wrong-color", "wrong-value", "counter",
                "low-life", "four-life", "moon", "forced-tap", "opponent-tap", "removal-no-target", "removal-target",
                "elf-main2", "counter-low", "counter-four", "haste", "main2-moon", "forced-counter", "kismet-counter", "removal-attack")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setLife(List.of("low-life","counter-low").contains(mode) ? 3 : List.of("four-life","counter-four").contains(mode) ? 4 : 20, null);
            q.setLife(20, null);
            g.getPhaseHandler().devModeSet(List.of("elf-main2","main2-moon").contains(mode) ? forge.game.phase.PhaseType.MAIN2 : forge.game.phase.PhaseType.MAIN1, p);
            String spell = switch (mode) {
                case "empty" -> null;
                case "bear", "wrong-value" -> "Grizzly Bears";
                case "wrong-color" -> "Savannah Lions";
                case "counter", "counter-low", "counter-four", "forced-counter", "kismet-counter" -> "Counterspell";
                case "haste" -> "Strangleroot Geist";
                case "removal-no-target", "removal-target", "removal-attack" -> "Unsummon";
                default -> "Llanowar Elves";
            };
            if (spell != null) addCardToZone(spell, p, ZoneType.Hand);
            if (mode.equals("bear") || mode.contains("counter")) addCard("Island",p);
            if (mode.equals("haste")) addCard("Forest",p);
            if (mode.equals("removal-target") || mode.equals("removal-attack")) addCard("Serra Angel",q);
            if (mode.equals("removal-attack")) addCard("Grizzly Bears",p);
            if (mode.contains("moon")) addCard("Blood Moon",q);
            if (mode.equals("opponent-tap") || mode.equals("kismet-counter")) addCard("Kismet",q);
            boolean tapped = mode.startsWith("forced-");
            Card land = addCardToZone("Breeding Pool", p, tapped ? ZoneType.Graveyard : ZoneType.Hand);
            g.getAction().checkStateEffects(true);
            if (tapped) {
                Card host = addCardToZone("Splendid Reclamation",p,ZoneType.Hand);
                SpellAbility sa = host.getFirstSpellAbility();
                sa.setActivatingPlayer(p);
                forge.game.ability.AbilityUtils.resolve(sa);
            } else {
                p.playLand(land,null);
            }
            finishSpyAction(g);
            Card body = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Breeding Pool")).findFirst().orElseThrow();
            System.out.println("TRACE shock-" + mode + "|" + p.getLife() + "|" + body.isTapped() + "|" + body.getType().hasSubtype("Forest"));
        }
    }

    private void runBasicLandLayers() {
        for (String mode : List.of("forest-swamp", "moon-last", "moon-first", "blanket-last", "moon-over-blanket", "limb-last", "limb-first")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            for (Player s : g.getPlayers()) s.setLife(20,null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            Card land = addCard("Wastes",q), nonbasic = addCard("Roiling Canopy",p);
            List<String> sources = switch (mode) {
                case "forest-swamp" -> List.of("Yavimaya, Cradle of Growth","Urborg, Tomb of Yawgmoth");
                case "moon-first" -> List.of("Blood Moon","Yavimaya, Cradle of Growth");
                case "moon-last" -> List.of("Yavimaya, Cradle of Growth","Blood Moon");
                case "blanket-last" -> List.of("Blood Moon","Blanket of Night");
                case "moon-over-blanket" -> List.of("Blanket of Night","Blood Moon");
                case "limb-last" -> List.of("Yavimaya, Cradle of Growth","Life and Limb");
                default -> List.of("Life and Limb","Yavimaya, Cradle of Growth");
            };
            Card last = null;
            for (String name : sources) {
                last = g.getAction().moveToPlay(addCardToZone(name,p,ZoneType.Hand),p,null,null);
                finishSpyAction(g);
                finishStack(g);
            }
            for (int step = 0; step < 2; step++) {
                if (step > 0) {
                    g.getAction().moveToGraveyard(last,null);
                    finishSpyAction(g);
                }
                List<String> details = new ArrayList<>();
                for (Card c : List.of(land,nonbasic)) {
                    StringBuilder colors = new StringBuilder();
                    for (String symbol : List.of("W","U","B","R","G","C"))
                        if (c.getManaAbilities().stream().anyMatch(sa -> sa.getManaPart().canProduce(symbol,sa))) colors.append(symbol);
                    details.add(c.getName() + "/" + c.getType().hasSubtype("Swamp") + "/" + c.getType().hasSubtype("Forest")
                        + "/" + c.getType().hasSubtype("Mountain") + "/" + c.isCreature() + "/" + colors);
                }
                System.out.println("TRACE basic-layer-" + mode + "-" + step + "|" + String.join(",",details));
            }
        }
    }

    private void runBatchEntries() {
        for (String mode : List.of("canopy", "reverse", "too-few", "entrant-gone", "target-gone", "moon",
                "diamond-first", "kodama-first", "no-land", "kodama-follow", "own-entry")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            for (Player s : g.getPlayers()) s.setLife(20,null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            boolean forest = List.of("canopy","reverse","too-few","entrant-gone","target-gone","moon").contains(mode);
            Card target = null;
            Card source;
            if (forest) {
                source = addCard("Roiling Canopy",p);
                addCards("Forest",mode.equals("too-few") ? 2 : mode.equals("entrant-gone") ? 3 : 5,p);
                target = addCard("Grizzly Bears",p);
                if (mode.equals("moon")) addCard("Blood Moon",q);
                List<String> names = mode.equals("reverse") ? List.of("Yavimaya, Cradle of Growth","Wastes") : List.of("Wastes","Yavimaya, Cradle of Growth");
                for (String land : names) addCardToZone(land,p,ZoneType.Graveyard);
            } else {
                source = addCard("Forest",p);
                if (mode.equals("own-entry")) {
                    addCard("Kodama of the East Tree",p);
                    addCardToZone("Runeclaw Bear",p,ZoneType.Hand);
                    addCardToZone("Island",p,ZoneType.Hand);
                    addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
                } else {
                    if (!mode.equals("no-land")) addCardToZone("Island",p,ZoneType.Hand);
                    if (mode.equals("kodama-follow")) addCardToZone("Memnite",p,ZoneType.Hand);
                    List<String> names = mode.equals("kodama-first") ? List.of("Kodama of the East Tree","Mox Diamond")
                            : List.of("Mox Diamond","Kodama of the East Tree");
                    for (String name : names) addCardToZone(name,p,ZoneType.Graveyard);
                }
            }
            g.getAction().checkStateEffects(true);
            SpellAbility action = forge.game.ability.AbilityFactory.getAbility(
                forest ? "DB$ ChangeZoneAll | ChangeType$ Land.YouCtrl | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True"
                       : "DB$ ChangeZoneAll | ChangeType$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Battlefield",source);
            action.setActivatingPlayer(p);
            forge.game.ability.AbilityUtils.resolve(action);
            finishSpyAction(g);
            batchState(mode,"entered",g,p);
            if (mode.equals("target-gone")) g.getAction().moveToHand(target,null);
            if (mode.equals("entrant-gone")) {
                Card land = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Wastes")).findFirst().orElseThrow();
                g.getAction().moveToHand(land,null);
            }
            finishSpyAction(g);
            finishStack(g);
            batchState(mode,"resolved",g,p);
        }
    }

    private void runAuraTaps() {
        for (String mode : List.of("enough", "short", "aura-gone", "subject-gone", "friendly", "tapped", "tapped-gone", "friendly-gone")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            for (Player s : g.getPlayers()) s.setLife(20, null);
            addCards("Island",mode.equals("short") ? 3 : 4,p);
            Card host = addCard("Sol Ring",mode.startsWith("friendly") ? p : q);
            if (mode.startsWith("tapped")) host.setTapped(true);
            Card spell = addCardToZone("Marooned",p,ZoneType.Hand);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            g.getAction().checkStateEffects(true);
            if (!cast(spell,p,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
            g.getStack().resolveStack();
            finishSpyAction(g);
            Card aura = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Marooned")).findFirst().orElseThrow();
            if (!host.isEnchantedBy(aura)) throw new AssertionError("Aura did not attach");
            trace("aura-tap-" + mode + "-trigger",g,p,q);
            if (mode.equals("aura-gone")) g.getAction().moveToHand(aura,null);
            if (List.of("subject-gone","tapped-gone","friendly-gone").contains(mode)) g.getAction().moveToHand(host,null);
            finishSpyAction(g);
            finishStack(g);
            trace("aura-tap-" + mode + "-resolved",g,p,q);
        }
    }

    private void runGraveyardKeywords() {
        for (String mode : List.of("beam", "empty", "marooned", "second-bear", "flashback", "harmonize", "harmonize-tap", "harmonize-tax")) {
            graveyardKeywordSequence(mode,true);
        }
    }

    private long graveyardKeywordSequence(String mode, boolean print) {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        for (Player s : g.getPlayers()) s.setLife(20, null);
        for (int i = 0; i < 4; i++) addCardToZone("Forest", p, ZoneType.Library);
        boolean tapForDiscount = mode.startsWith("harmonize-");
        boolean red = mode.startsWith("harmonize"), blueDraw = mode.equals("flashback");
        addCards(red ? "Mountain" : "Island", red ? (tapForDiscount ? (mode.endsWith("tax") ? 6 : 5) : 7) : blueDraw ? 2 : 3, p);
        if (tapForDiscount) addCard("Grizzly Bears",p);
        if (mode.endsWith("tax")) addCard("Thorn of Amethyst",q);
        String spell = red ? "Channeled Dragonfire" : blueDraw ? "Deep Analysis" : "Open Communications";
        Card card = addCardToZone(spell, p, ZoneType.Graveyard);
        if (!red && !blueDraw && !mode.equals("empty")) {
            Card bear = addCard("Grizzly Bears", p);
            if (mode.equals("marooned") || mode.equals("second-bear")) {
                addCard("Marooned", q).attachToEntity(bear, null);
            }
            if (mode.equals("second-bear")) addCard("Runeclaw Bear", p);
        }
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        g.getAction().checkStateEffects(true);
        long start = System.nanoTime();
        SpellAbility option = null;
        for (SpellAbility sa : card.getAllPossibleAbilities(p,true)) {
            if (sa.isFlashback() || sa.isHarmonize() || sa.isBeamMeUp()) {option = sa; break;}
        }
        if (print) System.out.println("TRACE grave-keyword-" + mode + "-offered|" + (option == null ? "-" : option.getPayCosts().getTotalMana().getCMC()));
        if (option != null) {
            option.setActivatingPlayer(p);
            if (tapForDiscount) {
                // Select the power-two option from GameActionUtil.addExtraKeywordCost.
                option = option.copy();
                int power = p.getCreaturesInPlay().getFirst().getNetPower();
                option.setOptionalKeywordAmount(option.getKeyword(),power);
            }
            if (!((PlayerControllerAi)p.getController()).playWithRollback(option,
                red ? sa -> sa.getTargets().add(q) : blueDraw ? sa -> sa.getTargets().add(p) : null))
                throw new AssertionError("graveyard keyword payment " + mode);
        }
        if (print) trace("grave-keyword-" + mode + "-paid",g,p,q);
        finishStack(g);
        long elapsed = System.nanoTime() - start;
        if (print) trace("grave-keyword-" + mode + "-resolved",g,p,q);
        if (print) System.out.println("TRACE grave-keyword-" + mode + "-exile|" + names(p.getCardsIn(ZoneType.Exile)));

        if (mode.equals("second-bear") && (!names(p.getCardsIn(ZoneType.Hand)).equals("Forest,Runeclaw Bear")
                || !names(p.getCardsIn(ZoneType.Exile)).equals("Open Communications")
                || p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count() != 3))
            throw new AssertionError("Beam me up payment and resolution");
        return elapsed;
    }

    private void runHeist() {
        for (String mode : List.of("free", "printed", "expensive", "source-gone", "stifle", "lands", "upkeep", "three-creatures", "mixed")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            addCards("Island", 5, p);
            addCard("Island", q);
            Card response = addCardToZone("Stifle", q, ZoneType.Hand);
            List<String> spells = switch (mode) {
                case "expensive" -> List.of("Air Elemental");
                case "lands" -> List.of();
                case "three-creatures" -> List.of("Air Elemental", "Grizzly Bears", "Flying Men");
                case "mixed" -> List.of("Air Elemental", "Lightning Bolt", "Sol Ring");
                default -> List.of("Lightning Bolt", "Lightning Bolt", "Lightning Bolt", "Lightning Bolt");
            };
            for (String name : spells) addCardToZone(name, q, ZoneType.Library);
            for (int i = 0; i < 4; i++) addCardToZone("Swamp", q, ZoneType.Library);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
            Card host;
            if (mode.equals("upkeep")) {
                host = addCard("Grenzo, Crooked Jailer", p);
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, p, 5);
                g.getTriggerHandler().resetActiveTriggers();
                g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,
                    forge.game.ability.AbilityKey.mapFromPlayer(p), false);
            } else {
                host = addCardToZone("Grenzo, Crooked Jailer", p, ZoneType.Hand);
                host = g.getAction().moveToPlay(host, p, null, null);
            }
            finishSpyAction(g);
            for (int step = 0; step < 4; step++) {
                if (step == 1) {
                    if (mode.equals("source-gone")) g.getAction().moveToGraveyard(host, null);
                    if (mode.equals("stifle")) {
                        var trigger = g.getStack().peekAbility();
                        if (!cast(response, q, sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
                    }
                    finishStack(g);
                    g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p, 5);
                }
                if (step == 2 && !q.getCardsIn(ZoneType.Exile).isEmpty()) {
                    castHeisted(p, q, mode.equals("printed"));
                }
                if (step == 3) finishStack(g);
                finishSpyAction(g);
                var exile = q.getCardsIn(ZoneType.Exile);
                Card hidden = exile.isEmpty() ? null : exile.getFirst();
                var cmd = p.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().endsWith("Heist Effect")).count();
                String stackCard = g.getStack().isEmpty() || !g.getStack().peekAbility().isSpell() ? "-" : g.getStack().peekAbility().getHostCard().getName();
                System.out.println("TRACE heist-" + mode + "-" + step + "|" + g.getStack().size() + "|" + q.getCardsIn(ZoneType.Library).size()
                    + "|" + exile.size() + "|" + (hidden != null && hidden.isFaceDown())
                    + "|" + (hidden != null && hidden.getView().canBeShownTo(p.getView()))
                    + "|" + (hidden != null && hidden.getView().canBeShownTo(q.getView()))
                    + "|" + (hidden == null ? 0 : hidden.getAllPossibleAbilities(p,true).size())
                    + "|" + cmd + "|" + stackCard + "|" + p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count()
                    + "|" + q.getLife() + "|" + q.getCardsIn(ZoneType.Graveyard).size());
            }
        }
    }

    private void runWillReplay() {
        for (String mode :
                List.of(
                        "five-swamps",
                        "scarce",
                        "blue",
                        "no-black",
                        "cheap",
                        "empty",
                        "land",
                        "opposing-yard",
                        "other-turn",
                        "main-two",
                        "end",
                        "stack",
                        "no-candidate")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            int swamps =
                    switch (mode) {
                        case "blue" -> 1;
                        case "no-black" -> 0;
                        case "cheap" -> 3;
                        case "scarce" -> 4;
                        default -> 5;
                    };
            addCards("Swamp", swamps, p);
            if (mode.equals("blue") || mode.equals("no-black")) addCards("Island", 5 - swamps, p);
            Card will = addCardToZone("Yawgmoth's Will", p, ZoneType.Hand);
            if (!mode.equals("empty"))
                addCardToZone(
                        mode.equals("land") ? "Forest" : "Time Walk",
                        mode.equals("opposing-yard") ? q : p,
                        ZoneType.Graveyard);
            if (mode.equals("cheap")) addCardToZone("Black Lotus", p, ZoneType.Graveyard);
            var phase =
                    switch (mode) {
                        case "main-two" -> forge.game.phase.PhaseType.MAIN2;
                        case "end" -> forge.game.phase.PhaseType.END_OF_TURN;
                        default -> forge.game.phase.PhaseType.MAIN1;
                    };
            g.getPhaseHandler().devModeSet(phase, mode.equals("other-turn") ? q : p, 5);
            if (mode.equals("stack")
                    && !cast(addCardToZone("Ornithopter", p, ZoneType.Hand), p, null))
                throw new AssertionError(mode);
            var pick =
                    forge.ai.simulation.WillReplay.sureCast(
                            p,
                            mode.equals("no-candidate")
                                    ? List.of()
                                    : List.of(will.getFirstSpellAbility()));
            boolean replay = false;
            if (pick != null) {
                if (!cast(will, p, null)) throw new AssertionError(mode);
                g.getStack().resolveStack();
                finishSpyAction(g);
                String name = mode.equals("cheap") ? "Black Lotus" : "Time Walk";
                Card prize =
                        p.getCardsIn(ZoneType.Graveyard).stream()
                                .filter(c -> c.getName().equals(name))
                                .findFirst()
                                .orElseThrow();
                replay = cast(prize, p, null);
                if (replay) {
                    g.getStack().resolveStack();
                    finishSpyAction(g);
                }
            }
            System.out.println(
                    "TRACE will-replay-"
                            + mode
                            + "|"
                            + (pick != null)
                            + "|"
                            + replay
                            + "|"
                            + names(p.getCardsIn(ZoneType.Graveyard))
                            + "|"
                            + names(p.getCardsIn(ZoneType.Exile))
                            + "|"
                            + g.getPhaseHandler().getExtraTurnForPlayer(p)
                            + "|"
                            + g.getStack().size());
        }
    }

    private void runCastingEntryChoices() {
        for (String position : List.of("graveyard", "hand", "library", "empty", "blue", "tie", "morph", "foretell", "foretell-color")) {
            boolean color = position.equals("blue") || position.equals("tie") || position.equals("foretell-color");
            String source = color ? "Iona, Shield of Emeria" : position.equals("hand") ? "Nevermore" : "Meddling Mage";
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            addCards("Plains",9,p); addCard("Island",p);
            if (position.equals("graveyard")) {
                addCardToZone("Shock",q,ZoneType.Graveyard); addCardToZone("Wrath of God",q,ZoneType.Hand);
            } else if (position.equals("hand")) {
                addCardToZone("Mountain",q,ZoneType.Graveyard); addCardToZone("Lightning Bolt",q,ZoneType.Hand);
            } else if (position.equals("library")) {
                addCardToZone("Counterspell",q,ZoneType.Library);
            } else if (position.equals("morph")) {
                addCard("Exalted Angel",q).turnFaceDown();
            } else if (position.startsWith("foretell")) {
                Card exiled = addCardToZone("Saw It Coming",q,ZoneType.Exile);
                exiled.setForetold(true);
                exiled.turnFaceDown(true);
            } else if (color) {
                addCardToZone("Ancestral Recall",q,ZoneType.Hand); addCardToZone("Wrath of God",q,ZoneType.Graveyard);
                if (position.equals("blue")) addCardToZone("Counterspell",q,ZoneType.Library);
            }
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p,5);
            Card host=addCardToZone(source,p,ZoneType.Hand);
            if (!cast(host,p,null)) throw new AssertionError("failed to cast "+source);
            game.getStack().resolveStack(); finishSpyAction(game);
            Card permanent = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(source)).findFirst().orElseThrow();
            String choice = color ? permanent.getChosenColors().iterator().next().toLowerCase(java.util.Locale.ROOT) : permanent.getNamedCard();
            System.out.println("TRACE casting-choice-"+position+"|"+source+"|"+choice);
        }
    }

    private boolean canCastFromHand(Player p, String name) {
        var host = p.getCardsIn(ZoneType.Hand).stream().filter(c -> c.getName().equals(name)).findFirst();
        if (host.isEmpty()) return false;
        SpellAbility ability = host.get().getFirstSpellAbility();
        ability.setActivatingPlayer(p);
        p.getGame().getPhaseHandler().setPriority(p);
        var spell = (forge.game.spellability.Spell)ability;
        Card proposed = spell.canPlayFromHost();
        return proposed != null && spell.checkRestrictions(proposed,p);
    }

    private void runCastRestrictions() {
        for (String rule : List.of("none", "Meddling Mage", "Nevermore", "Iona, Shield of Emeria",
                "Dosan the Falling Leaf", "Teferi, Mage of Zhalfir", "Rule of Law", "Arcane Laboratory", "Deafening Silence",
                "Ethersworn Canonist", "Gaddock Teeg", "Orim's Chant", "kicked", "Silence")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1); p.setLife(20,null); q.setLife(20,null);
            for (Player owner : List.of(p,q)) {
                addCards("Mountain",3,owner); addCards("Plains",3,owner);
                addCardToZone("Lightning Bolt",owner,ZoneType.Hand);
                addCardToZone("Shock",owner,ZoneType.Hand);
            }
            addCardToZone("Raging Goblin",p,ZoneType.Hand); addCardToZone("Memnite",p,ZoneType.Hand);
            addCardToZone("Wrath of God",p,ZoneType.Hand); addCardToZone("Memnite",q,ZoneType.Hand);
            Card attacker = addCard("Grizzly Bears",p);
            attacker.setSickness(false);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p,5);
            Card host = null;
            for (int step=0; step<5; step++) {
                if (step == 1 && !rule.equals("none")) {
                    if (rule.equals("Orim's Chant") || rule.equals("kicked") || rule.equals("Silence")) {
                        boolean targeted = !rule.equals("Silence");
                        Card spell = addCardToZone(targeted ? "Orim's Chant" : "Silence",q,ZoneType.Hand);
                        SpellAbility ability = spell.getFirstSpellAbility();
                        ability.setActivatingPlayer(q);
                        if (rule.equals("kicked")) {
                            var cost = forge.game.GameActionUtil.getOptionalCostValues(ability).stream()
                                .filter(c -> c.getType() == forge.game.spellability.OptionalCost.Kicker1).toList();
                            if (cost.isEmpty()) throw new AssertionError("could not find kicker");
                            ability = forge.game.GameActionUtil.addOptionalCosts(ability,cost);
                        }
                        if (!((PlayerControllerAi)q.getController()).playWithRollback(ability,
                                targeted ? sa -> sa.getTargets().add(p) : null)) throw new AssertionError("failed to cast "+rule);
                        g.getStack().resolveStack();
                    } else {
                        host = addCard(rule,q);
                        if (rule.equals("Meddling Mage") || rule.equals("Nevermore")) host.setNamedCards(List.of("Lightning Bolt"));
                        if (rule.equals("Iona, Shield of Emeria")) host.setChosenColors(List.of("Red"));
                    }
                } else if (step == 2) {
                    Player caster = canCastFromHand(p,"Shock") ? p : canCastFromHand(q,"Shock") ? q : null;
                    if (caster != null) {
                        Card shock = caster.getCardsIn(ZoneType.Hand).stream().filter(c -> c.getName().equals("Shock")).findFirst().orElseThrow();
                        if (!cast(shock,caster,sa -> sa.getTargets().add(caster == p ? q : p))) throw new AssertionError("failed to cast Shock");
                    }
                } else if (step == 3 && !g.getStack().isEmpty()) {
                    g.getStack().resolveStack();
                } else if (step == 4 && host != null) {
                    g.getAction().moveToHand(host,null);
                }
                finishSpyAction(g);
                List<String> allowed = new ArrayList<>();
                for (String probe : List.of("Lightning Bolt","Raging Goblin","Memnite","Wrath of God")) {
                    if (canCastFromHand(p,probe)) allowed.add(probe);
                }
                boolean opponentBolt = canCastFromHand(q,"Lightning Bolt");
                boolean flashCreature = canCastFromHand(q,"Memnite");
                g.getPhaseHandler().setPriority(p);
                boolean attack = forge.game.combat.CombatUtil.canAttack(attacker,q);
                System.out.println("TRACE cast-limit-"+rule+"-"+step+"|"+String.join(",",allowed)+"|"+opponentBolt+"|"
                        +flashCreature+"|"+attack+"|"+p.getLife()+"/"+q.getLife()+"|"+g.getStack().size());
            }
        }
    }

    private void runModalCosts() {
        for (String scenario : List.of("crush-both", "crush-single", "crush-response",
                "escalate-one", "escalate-two", "spree-one", "spree-two", "journey-one", "journey-entwined")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(0);
            q.setTeam(1);
            p.setLife(20, null);
            q.setLife(20, null);
            boolean journey = scenario.startsWith("journey"), escalate = scenario.startsWith("escalate");
            boolean single = scenario.endsWith("one") || scenario.endsWith("single");
            String spell = journey ? "Journey of Discovery" : escalate ? "Collective Resistance"
                : scenario.startsWith("spree") ? "Requisition Raid" : "Crush Contraband";
            int lands = journey ? (single ? 3 : 6) : scenario.startsWith("crush") ? 4 : single ? 2 : 3;
            addCards(journey || escalate ? "Forest" : "Plains", lands, p);
            Card host = addCardToZone(spell, p, ZoneType.Hand);
            Card ring = null;
            if (journey) {
                addCardToZone("Plains", p, ZoneType.Library);
                addCardToZone("Forest", p, ZoneType.Library);
            } else {
                ring = addCard("Sol Ring", q);
                if (!single) addCard("Honor of the Pure", q);
            }
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, p, 5);
            finishSpyAction(game);
            for (int step = 0; step < (journey ? 6 : 4); step++) {
                if (step == 1) {
                    SpellAbility sa = host.getFirstSpellAbility();
                    sa.setActivatingPlayer(p);
                    PlayerControllerAi controller = (PlayerControllerAi)p.getController();
                    if (journey) {
                        var options = forge.game.GameActionUtil.getOptionalCostValues(sa);
                        sa = forge.game.GameActionUtil.addOptionalCosts(sa, controller.chooseOptionalCosts(sa, options));
                    }
                    if (scenario.equals("journey-one")) {
                        // Forge randomizes affordable single modes. Prescribe the library search in both engines.
                        var choices = forge.game.ability.effects.CharmEffect.makePossibleOptions(sa);
                        sa.setChosenList(new ArrayList<>(List.of(choices.get(0))));
                    } else if (controller.getAi().canPlaySa(sa) != AiPlayDecision.WillPlay) {
                        throw new AssertionError("AI declined " + scenario);
                    }
                    if (!controller.playWithRollback(sa, null)) throw new AssertionError("failed to cast " + scenario);
                } else if (step == 2 && scenario.endsWith("response")) {
                    game.getAction().moveToHand(ring, null);
                } else if (step == 3) {
                    game.getStack().resolveStack();
                } else if (step >= 4) {
                    String basic = step == 4 ? "Forest" : "Plains";
                    Card land = p.getCardsIn(ZoneType.Hand).stream().filter(c -> basic.equals(c.getName())).findFirst().orElseThrow();
                    if (p.canPlayLand(land, false, null)) p.playLand(land, null);
                }
                finishSpyAction(game);
                System.out.println("TRACE modal-cost-" + scenario + "-" + step + "|" + game.getStack().size() + "|"
                    + state(p) + "|" + state(q) + "|" + names(q.getCardsIn(ZoneType.Battlefield)) + "|"
                    + names(q.getCardsIn(ZoneType.Exile)) + "|" + names(p.getCardsIn(ZoneType.Library)) + "|"
                    + (p.getMaxLandPlays() - p.getLandsPlayedThisTurn()));
            }
        }
    }

    private void runRepopulate() {
        for (String scenario : List.of("opponent", "self", "empty", "counter", "cycle")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            addCards("Forest", 2, p);
            Card spell = addCardToZone("Repopulate", p, ZoneType.Hand);
            addCardToZone("Island", p, ZoneType.Library); addCardToZone("Mountain", q, ZoneType.Library);
            addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
            addCardToZone("Swamp", q, ZoneType.Graveyard);
            if (!scenario.equals("empty")) {
                addCardToZone("Hill Giant", q, ZoneType.Graveyard); addCardToZone("Raging Goblin", q, ZoneType.Graveyard);
            }
            Card counter = null;
            if (scenario.equals("counter")) {
                addCards("Island", 2, q); counter = addCardToZone("Counterspell", q, ZoneType.Hand);
            }
            finishSpyAction(game);
            for (int step = 0; step < 4; step++) {
                if (step == 1 && scenario.equals("cycle")) {
                    SpellAbility cycling = spell.getSpellAbilities().stream().filter(SpellAbility::isCycling).findFirst().orElseThrow();
                    cycling.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(cycling, null)) throw new AssertionError("cycling Repopulate");
                } else if (step == 1) {
                    if (!cast(spell, p, sa -> sa.getTargets().add(scenario.equals("self") ? p : q))) throw new AssertionError("cast Repopulate");
                } else if (step == 2 && counter != null) {
                    SpellAbility pending = game.getStack().peekAbility();
                    if (!cast(counter, q, sa -> sa.getTargets().add(pending))) throw new AssertionError("counter Repopulate");
                } else if (step == 3) {
                    while (!game.getStack().isEmpty()) { game.getStack().resolveStack(); finishSpyAction(game); }
                }
                finishSpyAction(game);
                System.out.println("TRACE repopulate-" + scenario + "-" + step + "|" + game.getStack().size() + "|"
                    + state(p) + "|" + state(q) + "|" + names(p.getCardsIn(ZoneType.Library)) + "|" + names(q.getCardsIn(ZoneType.Library)));
            }
        }
    }

    private void runHellrider() {
        for (String scenario : List.of("attack", "idle", "stifle", "bounce", "two-sources")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            Card rider = addCard("Hellrider", p);
            Card goblin = addCard("Raging Goblin", p);
            if (scenario.equals("two-sources")) addCard("Hellrider", p);
            boolean counter = scenario.equals("stifle");
            Card response = null;
            if (counter || scenario.equals("bounce")) {
                addCard("Island", q);
                response = addCardToZone(counter ? "Stifle" : "Unsummon", q, ZoneType.Hand);
            }
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS, p);
            var combat = new forge.game.combat.Combat(p);
            game.getPhaseHandler().setCombat(combat);
            finishSpyAction(game);
            for (int step = 0; step < 6; step++) {
                if (step == 1) {
                    if (!scenario.equals("idle")) { combat.addAttacker(rider, q); rider.setTapped(true); }
                    combat.addAttacker(goblin, q); goblin.setTapped(true);
                    for (Card c : combat.getAttackers())
                        forge.game.combat.CombatUtil.checkDeclaredAttacker(game, c, combat, true);
                } else if (step == 2 && response != null) {
                    SpellAbility pending = game.getStack().peekAbility();
                    if (!cast(response, q, sa -> { if (counter) sa.getTargets().add(pending); else sa.getTargets().add(rider); }))
                        throw new AssertionError("failed Hellrider response " + scenario);
                } else if (step == 3) {
                    game.getStack().resolveStack();
                } else if (step == 4) {
                    while (!game.getStack().isEmpty()) { game.getStack().resolveStack(); finishSpyAction(game); }
                } else if (step == 5) {
                    game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS, p, false);
                    for (Card c : combat.getAttackers()) combat.setBlocked(c, false);
                    combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
                    game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE, p, false);
                    combat.assignCombatDamage(false); combat.dealAssignedDamage();
                }
                finishSpyAction(game);
                System.out.println("TRACE hellrider-" + scenario + "-" + step + "|" + game.getStack().size()
                    + "|" + state(p) + "|" + state(q));
            }
        }
    }

    private void runNinjutsu() {
        for (String scenario : List.of("draw", "counter", "stifle-draw", "first", "after", "command", "infiltrator", "reenter", "double-activation")) {
            ninjutsuSequence(scenario, true);
        }
    }

    private long ninjutsuSequence(String scenario, boolean trace) {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        boolean command = scenario.equals("command");
        boolean twice = scenario.equals("double-activation");
        Card attacker = addCard(scenario.equals("first") ? "White Knight" : "Grizzly Bears",p);
        Card other = twice || command || scenario.equals("infiltrator") ? addCard(twice ? "Grizzly Bears" : "Ninja of the New Moon",p) : null;
        addCards("Island",twice ? 4 : 2,p);
        if (command || scenario.equals("infiltrator")) addCard("Swamp",p);
        Card ninja = addCardToZone(command ? "Yuriko, the Tiger's Shadow" : scenario.equals("infiltrator") ? "Ingenious Infiltrator" : "Ninja of the Deep Hours",p,command ? ZoneType.Command : ZoneType.Hand);
        addCardToZone("Hill Giant",p,ZoneType.Library); addCardToZone("Forest",p,ZoneType.Library);
        if (scenario.equals("draw")) for (int i=0;i<3;i++) addCardToZone("Island",p,ZoneType.Library);
        Card counter = null;
        if (scenario.equals("counter") || scenario.equals("stifle-draw")) {
            addCard("Island",q); counter = addCardToZone("Stifle",q,ZoneType.Hand);
        }
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,p);
        var combat = new forge.game.combat.Combat(p);
        g.getPhaseHandler().setCombat(combat);
        combat.addAttacker(attacker,q); attacker.setTapped(true);
        if (other!=null) { combat.addAttacker(other,q); other.setTapped(true); }
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS,p,false);
        combat.setBlocked(attacker,false); if (other!=null) combat.setBlocked(other,false);
        combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
        finishSpyAction(g);
        if (scenario.equals("first") || scenario.equals("after")) {
            boolean early = scenario.equals("first");
            g.getPhaseHandler().devModeSet(early ? forge.game.phase.PhaseType.COMBAT_FIRST_STRIKE_DAMAGE : forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
            combat.assignCombatDamage(early); combat.dealAssignedDamage(); finishSpyAction(g);
            if (!early) g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_END,p,false);
        }
        long start = System.nanoTime();
        for (int step=0;step<7;step++) {
            if (step==1 || step==2 && twice) {
                SpellAbility ability = ninja.getSpellAbilities().stream().filter(a->a.isNinjutsu() && a.getRestrictions().getZone()==(command ? ZoneType.Command : ZoneType.Hand)).findFirst().orElseThrow();
                ability.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError("ninjutsu "+scenario+" step "+step);
            } else if (step==2 && scenario.equals("counter") || step==5 && scenario.equals("stifle-draw")) {
                SpellAbility pending = g.getStack().peekAbility();
                if (!cast(counter,q,sa->sa.getTargets().add(pending))) throw new AssertionError("counter "+scenario);
            } else if (step==2 && scenario.equals("reenter")) {
                Card body=g.getAction().moveToPlay(ninja,p,null,forge.game.ability.AbilityKey.newMap());
                g.getAction().moveToHand(body,null); finishSpyAction(g);
            } else if (step==3 || step==6) {
                while (!g.getStack().isEmpty()) { g.getStack().resolveStack(); finishSpyAction(g); }
            } else if (step==4 && !scenario.equals("after")) {
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
                combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(g);
            }
            if (!trace) continue;
            List<String> active = new ArrayList<>();
            for (Card c:p.getCreaturesInPlay()) if(combat.isAttacking(c)) active.add(c.getName());
            Collections.sort(active);
            System.out.println("TRACE ninjutsu-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+String.join(",",active)+"|"+state(p)+"|"+state(q)+"|"+names(p.getCardsIn(ZoneType.Command))+"|"+p.getCardsIn(ZoneType.Library).size());
        }
        long elapsed = System.nanoTime() - start;
        if (scenario.equals("draw") && (q.getLife() != 18 || !g.getStack().isEmpty()
                || !names(p.getCardsIn(ZoneType.Hand)).equals("Grizzly Bears,Hill Giant")
                || p.getCardsIn(ZoneType.Library).size() != 4 || p.getCreaturesInPlay().size() != 1
                || !p.getCreaturesInPlay().getFirst().isTapped()
                || !combat.isAttacking(p.getCreaturesInPlay().getFirst()))) {
            throw new AssertionError("unexpected ninjutsu combat and draw outcome");
        }
        return elapsed;
    }

    private void runBloodrush() {
        for (String scenario : List.of("trample", "deathtouch", "first", "double", "stifle", "bounce", "lands", "return", "maaka", "charger", "scorch", "goliath", "goblin", "horn", "swine", "between")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            Card bear = addCard("Grizzly Bears", p);
            addCards("Mountain", 2, p); addCards("Forest", 3, p);
            if (scenario.equals("goliath")) addCards("Forest", 2, p);
            String name = switch (scenario) {
                case "lands" -> "Rubblehulk";
                case "return" -> "Pyrewild Shaman";
                case "maaka" -> "Rubblebelt Maaka";
                case "charger" -> "Scab-Clan Charger";
                case "scorch" -> "Scorchwalker";
                case "goliath" -> "Skarrg Goliath";
                case "goblin" -> "Skinbrand Goblin";
                case "horn" -> "Slaughterhorn";
                case "swine" -> "Zhur-Taa Swine";

                case "deathtouch" -> "Wasteland Viper";
                case "first", "between" -> "Viashino Shanktail";
                case "double" -> "Wrecking Ogre";
                default -> "Ghor-Clan Rampager";
            };
            Card knight = scenario.equals("between") ? addCard("White Knight", p) : null;
            Card source = addCardToZone(name, p, ZoneType.Hand);
            Card blocker = switch (scenario) {
                case "deathtouch" -> addCard("Craw Wurm", q);
                case "trample", "stifle", "bounce", "first" -> addCard("Hill Giant", q);
                default -> null;
            };
            Card mine = scenario.equals("lands") ? addCard("Strip Mine", q) : null;
            Card response = null;
            if (scenario.equals("stifle") || scenario.equals("bounce")) {
                addCard("Island", q);
                response = addCardToZone(scenario.equals("stifle") ? "Stifle" : "Unsummon", q, ZoneType.Hand);
            }
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS, p);
            var combat = new forge.game.combat.Combat(p);
            g.getPhaseHandler().setCombat(combat);
            combat.addAttacker(bear, q); bear.setTapped(true);
            if (knight != null) { combat.addAttacker(knight,q); knight.setTapped(true); }
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS, p, false);
            if (blocker != null) combat.addBlocker(bear, blocker);
            combat.setBlocked(bear, blocker != null);
            if (knight != null) combat.setBlocked(knight,false);
            combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
            finishSpyAction(g);
            if (knight != null) {
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_FIRST_STRIKE_DAMAGE, p, false);
                combat.assignCombatDamage(true); combat.dealAssignedDamage(); finishSpyAction(g);
            }
            for (int step = 0; step < (scenario.equals("return") ? 6 : 5); step++) {
                if (step == 1) {
                    SpellAbility pump = source.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.Pump).findFirst().orElseThrow();
                    pump.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(pump, sa -> sa.getTargets().add(bear))) throw new AssertionError(name);
                } else if (step == 2 && response != null) {
                    SpellAbility pending = g.getStack().peekAbility();
                    if (!cast(response, q, sa -> { if (scenario.equals("stifle")) sa.getTargets().add(pending); else sa.getTargets().add(bear); })) throw new AssertionError("bloodrush response");
                } else if (step == 2 && mine != null) {
                    Card land = p.getLandsInPlay().stream().filter(c -> c.getName().equals("Forest") && c.isTapped()).findFirst().orElseThrow();
                    SpellAbility destroy = mine.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.Destroy).findFirst().orElseThrow();
                    destroy.setActivatingPlayer(q);
                    if (!((PlayerControllerAi)q.getController()).playWithRollback(destroy, sa -> sa.getTargets().add(land))) throw new AssertionError("Strip Mine");
                } else if (step == 3 || step == 5) {
                    while (!g.getStack().isEmpty()) { g.getStack().resolveStack(); finishSpyAction(g); }
                } else if (step == 4) {
                    if (scenario.equals("first") || scenario.equals("double")) {
                        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_FIRST_STRIKE_DAMAGE, p, false);
                        combat.assignCombatDamage(true); combat.dealAssignedDamage(); finishSpyAction(g);
                    }
                    g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE, p, false);
                    combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(g);
                }
                String stats = bear.isInZone(ZoneType.Battlefield) ? bear.getNetPower() + "/" + bear.getNetToughness() : "-";
                System.out.println("TRACE bloodrush-" + scenario + "-" + step + "|" + g.getStack().size() + "|" + stats + "|" + state(p) + "|" + state(q));
            }
        }
    }

    private void runDragonCombat() {
        for (String scenario : List.of("unblocked", "trade", "stifle")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            addCards("Mountain", 4, p);
            Card dragon = addCard("Shivan Dragon",p);
            Card blocker = scenario.equals("unblocked") ? null : addCard("Goliath Sphinx",q);
            Card counter = null;
            if (scenario.equals("stifle")) { addCard("Island",q); counter = addCardToZone("Stifle",q,ZoneType.Hand); }
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,p);
            var combat = new forge.game.combat.Combat(p);
            g.getPhaseHandler().setCombat(combat);
            combat.addAttacker(dragon,q); dragon.setTapped(true);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS,p,false);
            if (blocker != null) combat.addBlocker(dragon,blocker);
            combat.setBlocked(dragon,blocker != null);
            combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
            finishSpyAction(g);
            for (int step = 0; step < 5; step++) {
                if (step > 0 && step <= 2) {
                    SpellAbility pump = dragon.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.Pump).findFirst().orElseThrow();
                    pump.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(pump,null)) throw new AssertionError("firebreathing payment");
                    if (counter != null && step == 2) {
                        SpellAbility target = g.getStack().peekAbility();
                        if (!cast(counter,q,sa -> sa.getTargets().add(target))) throw new AssertionError("counter firebreathing");
                    }
                }
                if (step == 1 || step == 3) {
                    while (!g.getStack().isEmpty()) { g.getStack().resolveStack(); finishSpyAction(g); }
                }
                if (step == 4) {
                    g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
                    combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(g);
                }
                String power = dragon.isInZone(ZoneType.Battlefield) ? Integer.toString(dragon.getNetPower()) : "-";
                System.out.println("TRACE dragon-combat-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+power+"|"+state(p)+"|"+state(q));
            }
        }
    }

    private void runMorphCombat() {
        for (String scenario : List.of("hit", "block", "trade", "stifle")) {
            Game g=initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            addCards("Plains",4,p);
            Card angel=addCard("Exalted Angel",p);
            angel.turnFaceDown(); angel.setSickness(false);
            Card blocker=scenario.equals("hit") ? null : addCard(scenario.equals("trade") ? "Craw Wurm" : "Hill Giant",q);
            Card response=null;
            if (scenario.equals("stifle")) { addCard("Island",q); response=addCardToZone("Stifle",q,ZoneType.Hand); }
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,p);
            var combat=new forge.game.combat.Combat(p);
            g.getPhaseHandler().setCombat(combat); combat.addAttacker(angel,q); angel.setTapped(true);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS,p,false);
            if (blocker!=null) combat.addBlocker(angel,blocker);
            combat.setBlocked(angel,blocker!=null);
            combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
            finishSpyAction(g);
            SpellAbility up=angel.getAllPossibleAbilities(p,false).stream().filter(SpellAbility::isTurnFaceUp).findFirst().orElseThrow();
            up.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(up,null)) throw new AssertionError("turn angel up");
            for (int step=0;step<3;step++) {
                if (step==1) {
                    g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
                    combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(g);
                }
                if (step==2) {
                    if (response!=null) {
                        SpellAbility trigger=g.getStack().peekAbility();
                        if (!cast(response,q,sa->sa.getTargets().add(trigger))) throw new AssertionError("stifle life gain");
                    }
                    while (!g.getStack().isEmpty()) {g.getStack().resolveStack(); finishSpyAction(g);}
                }
                System.out.println("TRACE morph-combat-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+p.getLife()+"|"+q.getLife()+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(q.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }
    private void runBombardment() {
        for (String scenario : List.of("lethal","stifle")) {
            Game g=initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(1,null);
            Card bombardment=addCard("Goblin Bombardment",p);
            addCard("Serra Angel",p);addCard("Island",q);
            Card response=scenario.equals("stifle") ? addCardToZone("Stifle",q,ZoneType.Hand) : null;
            moveToMain2(g,p);
            SpellAbility action=bombardment.getAllPossibleAbilities(p,false).stream().filter(sa->sa.getApi()==forge.game.ability.ApiType.DealDamage).findFirst().orElseThrow();
            action.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(action,sa->sa.getTargets().add(q))) throw new AssertionError("pay Bombardment");
            for(int step=0;step<2;step++){
                if (step==1) {
                    if(response!=null){
                        SpellAbility ability=g.getStack().peekAbility();
                        if (!cast(response,q,sa->sa.getTargets().add(ability))) throw new AssertionError("stifle Bombardment");
                    }
                    while(!g.getStack().isEmpty()){g.getStack().resolveStack();finishSpyAction(g);}
                }
                System.out.println("TRACE bombardment-"+scenario+"-"+step+"|"+g.getStack().size()+"|"+q.getLife()+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(q.getCardsIn(ZoneType.Graveyard)));
            }
        }
    }
    private void runPumpAfterBlocks() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        p.setLife(20, null); q.setLife(2, null);
        Card ogre = addCard("Gray Ogre", p), trader = addCard("Dwarven Trader", p), wizard = addCard("Fugitive Wizard", q);
        ogre.setSickness(false); trader.setSickness(false);
        addCard("Mountain", p);
        Card trick = addCardToZone("Brute Force",p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,p);
        forge.game.combat.Combat combat = new forge.game.combat.Combat(p);
        g.getPhaseHandler().setCombat(combat);
        combat.addAttacker(ogre,q); combat.addAttacker(trader,q);
        ogre.setTapped(true); trader.setTapped(true);
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_BLOCKERS,p,false);
        combat.addBlocker(ogre,wizard); combat.setBlocked(ogre,true); combat.setBlocked(trader,false);
        combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
        finishSpyAction(g);
        SpellAbility picked = new forge.ai.simulation.SpellAbilityPicker(p).chooseSpellAbilityToPlay(null);
        if (picked == null || picked.getHostCard() != trick) throw new AssertionError("combat trick");
        Card target = picked.getTargetCard();
        for (int step=0;step<4;step++) {
            if (step==1 && !cast(trick,p,sa->sa.getTargets().add(target))) throw new AssertionError("Brute Force");
            if (step==2) {g.getStack().resolveStack();finishSpyAction(g);}
            if (step==3) {
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
                combat.assignCombatDamage(false); combat.dealAssignedDamage();finishSpyAction(g);
            }
            System.out.println("TRACE pump-after-blocks-"+step+"|"+target.getName()+"|"+g.getStack().size()+"|"+trader.getNetPower()+"/"+trader.getNetToughness()+"|"+q.getLife());
        }
    }
    private void runTargetClauses() {
        for (String name : List.of("Appeal to Eirdu", "Rites of Reaping", "Incremental Growth", "Arc Trail")) {
            for (int removed = 0; removed < 3; removed++) {
                Game g = initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(1); q.setTeam(0);
                Card bear = addCard("Grizzly Bears", p), giant = addCard("Hill Giant", p), men = addCard("Flying Men", q);
                addCards("Forest", 5, p); addCard("Swamp", p); addCard("Mountain", p); addCard("Plains", p);
                addCard("Island", q);
                Card spell = addCardToZone(name, p, ZoneType.Hand), bounce = addCardToZone("Unsummon", q, ZoneType.Hand);
                moveToMain2(g, p);
                Card second = name.equals("Appeal to Eirdu") || name.equals("Incremental Growth") ? giant : men;
                if (!cast(spell, p, sa -> {
                    sa.getTargets().add(bear);
                    if (name.equals("Appeal to Eirdu")) sa.getTargets().add(second);
                    else sa.getSubAbility().getTargets().add(second);
                    if (name.equals("Incremental Growth")) sa.getSubAbility().getSubAbility().getTargets().add(men);
                })) throw new AssertionError(name);
                for (int step = 0; step < 3; step++) {
                    if (step == 1 && removed > 0) {
                        Card target = removed == 1 ? bear : second;
                        if (!cast(bounce,q,sa->sa.getTargets().add(target))) throw new AssertionError("Unsummon");
                        g.getStack().resolveStack(); finishSpyAction(g);
                    }
                    if (step == 2) {g.getStack().resolveStack(); finishSpyAction(g);}
                    List<String> stats = new ArrayList<>();
                    for (Card c : List.of(bear, giant, men)) {
                        stats.add(g.getCardsIn(ZoneType.Battlefield).contains(c) ? c.getNetPower()+"/"+c.getNetToughness()+"/"+c.getDamage() : "-");
                    }
                    System.out.println("TRACE target-clauses-"+name+"-"+removed+"-"+step+"|"+g.getStack().size()+"|"+String.join(",",stats));
                }
            }
        }
    }
    private void runReinforceAndScavenge() {
        for(int countered=0;countered<3;countered++) {
            Game game=initAndCreateGame(); Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card bear=addCard("Grizzly Bears",p), giant=addCard("Hill Giant",p);
            addCards("Forest",9,p); addCard("Island",q);
            Card host=addCardToZone("Bannerhide Krushok",p,ZoneType.Hand), stifle=addCardToZone("Stifle",q,ZoneType.Hand);
            moveToMain2(game,p);
            for(int step=0;step<4;step++) {
                if(step%2==0) {
                    Card source=step==0?host:p.getCardsIn(ZoneType.Graveyard).getFirst();
                    forge.game.keyword.Keyword keyword=step==0?forge.game.keyword.Keyword.REINFORCE:forge.game.keyword.Keyword.SCAVENGE;
                    SpellAbility ab=source.getSpellAbilities().stream().filter(sa->sa.isKeyword(keyword)).findFirst().orElseThrow();
                    Card recipient=step==0?bear:giant;
                    ab.setActivatingPlayer(p);
                    if(!((PlayerControllerAi)p.getController()).playWithRollback(ab,sa->sa.getTargets().add(recipient))) throw new AssertionError(keyword);
                } else {
                    SpellAbility target=game.getStack().peekAbility();
                    if((step==1 && countered==1 || step==3 && countered==2) && !cast(stifle,q,sa->sa.getTargets().add(target))) throw new AssertionError("Stifle");
                    while(!game.getStack().isEmpty()) {game.getStack().resolveStack(); finishSpyAction(game);}
                }
                System.out.println("TRACE reinforce-"+countered+"-"+step+"|"+game.getStack().size()+"|"+p.getCardsIn(ZoneType.Hand).size()+"/"+p.getCardsIn(ZoneType.Graveyard).size()+"/"+p.getCardsIn(ZoneType.Exile).size()+"|"+bear.getCounters(forge.game.card.CounterEnumType.P1P1)+"/"+giant.getCounters(forge.game.card.CounterEnumType.P1P1)+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
            }
        }
    }
    private void runForecast() {
        for (String name : List.of("Sky Hussar","Skyscribing")) for (boolean countered : List.of(false,true)) {
            Game game=initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card host=addCardToZone(name,p,ZoneType.Hand);
            Card stifle=addCardToZone("Stifle",q,ZoneType.Hand);
            for(int i=0;i<3;i++) {addCardToZone("Island",p,ZoneType.Library); addCardToZone("Forest",q,ZoneType.Library);}
            if(name.equals("Sky Hussar")) for(int i=0;i<2;i++) addCard("Savannah Lions",p).setSickness(true);
            else addCards("Island",3,p);
            addCard("Island",q);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP,p);
            game.getAction().checkStateEffects(true);
            SpellAbility ab=host.getSpellAbilities().stream().filter(sa->sa.hasParam("Forecast")).findFirst().orElseThrow();
            ab.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ab,null)) throw new AssertionError(name);
            for(int step=0;step<2;step++) {
                if(step==1) {
                    SpellAbility target=game.getStack().peekAbility();
                    if(countered && !cast(stifle,q,sa->sa.getTargets().add(target))) throw new AssertionError(name);
                    while(!game.getStack().isEmpty()) {game.getStack().resolveStack(); finishSpyAction(game);}
                }
                System.out.println("TRACE forecast-"+name+"-"+countered+"-"+step+"|"+game.getStack().size()+"|"+names(p.getCardsIn(ZoneType.Hand))+"|"+names(q.getCardsIn(ZoneType.Hand))+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count()+"|"+p.getCardsIn(ZoneType.Library).size()+"/"+q.getCardsIn(ZoneType.Library).size());
            }
        }
        Game game=initAndCreateGame(); Player p=game.getPlayers().get(1),q=game.getPlayers().get(0);
        Card lion=addCard("Savannah Lions",p), bear=addCard("Grizzly Bears",q);
        addCards("Plains",3,p);addCards("Island",2,p);
        Card hussar=addCardToZone("Sky Hussar",p,ZoneType.Hand);
        moveToMain2(game,p); lion.setTapped(true); bear.setTapped(true);
        if(!cast(hussar,p,null)) throw new AssertionError("Sky Hussar spell");
        for(int step=0;step<3;step++) {
            if(step>0) {game.getStack().resolveStack(); finishSpyAction(game);}
            System.out.println("TRACE hussar-untap-"+step+"|"+game.getStack().size()+"|"+lion.isTapped()+"/"+bear.isTapped()+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.isLand()&&c.isTapped()).count());
        }
    }
    private void runCopySpell() {
        for (boolean second : List.of(false,true)) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            addCards("Island",3,p);
            Card giant = addCard("Hill Giant",q);
            if (second) addCard("Grizzly Bears",q);
            Card unsummon = addCardToZone("Unsummon",p,ZoneType.Hand);
            Card twincast = addCardToZone("Twincast",p,ZoneType.Hand);
            moveToMain2(game,p);
            if (!cast(unsummon,p,sa->sa.getTargets().add(giant))) throw new AssertionError("Unsummon");
            SpellAbility original = game.getStack().peekAbility();
            if (!cast(twincast,p,sa->sa.getTargets().add(original))) throw new AssertionError("Twincast");
            for (int step=0;step<4;step++) {
                if (step>0) {game.getStack().resolveStack(); finishSpyAction(game);}
                System.out.println("TRACE copy-spell-"+second+"-"+step+"|"+game.getStack().size()+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(q.getCardsIn(ZoneType.Hand))+"|"+names(q.getCardsIn(ZoneType.Battlefield)));
            }
        }
    }
    private void runChainLightning() {
        for (String mode : List.of("decline", "one-copy", "two-copies")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            fillLibrary(p, 4); fillLibrary(q, 4);
            addCards("Mountain", mode.equals("two-copies") ? 3 : 1, p);
            if (!mode.equals("decline")) addCards("Mountain", 2, q);
            Card bolt = addCardToZone("Chain Lightning", p, ZoneType.Hand);
            moveToMain2(g, p);
            if (!cast(bolt, p, a -> a.getTargets().add(q))) throw new AssertionError(mode);
            int step = 0;
            while (true) {
                System.out.printf("TRACE chain-lightning-%s-%d|%d|%d/%d|%d/%d|%d/%d%n", mode, step++, g.getStack().size(),
                        p.getLife(), q.getLife(), p.getLandsInPlay().stream().filter(Card::isTapped).count(),
                        q.getLandsInPlay().stream().filter(Card::isTapped).count(),
                        p.getCardsIn(ZoneType.Graveyard).size(), q.getCardsIn(ZoneType.Graveyard).size());
                if (g.getStack().isEmpty()) break;
                g.getStack().resolveStack(); finishSpyAction(g);
            }
        }
    }

    private void runHandSearch() {
        for (String name : List.of("Dimir Infiltrator", "Absorb Vis")) for (boolean countered : List.of(false,true)) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card host = addCardToZone(name,p,ZoneType.Hand);
            for (String land : List.of("Island","Swamp","Swamp")) addCard(land,p);
            for (String card : List.of("Grizzly Bears","Hill Giant","Swamp")) addCardToZone(card,p,ZoneType.Library);
            addCard("Island",q);
            Card stifle = addCardToZone("Stifle",q,ZoneType.Hand);
            moveToMain2(game,p);
            SpellAbility ab = host.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility() && sa.getApi()==forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
            ab.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ab,null)) throw new AssertionError(name);
            for (int step=0; step<2; step++) {
                if (step==1) {
                    SpellAbility target = game.getStack().peekAbility();
                    if (countered && !cast(stifle,q,sa->sa.getTargets().add(target))) throw new AssertionError("Stifle on "+name);
                    while (!game.getStack().isEmpty()) { game.getStack().resolveStack(); finishSpyAction(game); }
                }
                System.out.println("TRACE hand-search-"+name+"-"+countered+"-"+step+"|"+game.getStack().size()+"|"+names(p.getCardsIn(ZoneType.Hand))+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(p.getCardsIn(ZoneType.Library))+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
            }
        }
    }
    private void runDeferral() {
        for (boolean plot : List.of(false, true)) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            String name = plot ? "Slickshot Show-Off" : "Behold the Multiverse";
            Card hand = addCardToZone(name, p, ZoneType.Hand);
            addCards(plot ? "Mountain" : "Island", 4, p);
            for (int i=0;i<6;i++) addCardToZone("Island",p,ZoneType.Library);
            moveToMain2(game, p);
            SpellAbility action = hand.getSpellAbilities().stream().filter(sa -> plot ? sa.isPlotting() : sa.isForetelling()).findFirst().orElseThrow();
            action.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(action, null)) throw new AssertionError("defer "+name);
            finishSpyAction(game);
            Card exiled = p.getCardsIn(ZoneType.Exile).getFirst();
            int turn = game.getPhaseHandler().getTurn();
            for (int step=0;step<(plot?3:2);step++) {
                if (step>0) game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2,step==1?q:p,turn+step);
                SpellAbility play = exiled.getAllPossibleAbilities(p,true).stream().filter(sa -> sa.isSpell() && (sa.isForetold() || sa.getAlternativeCost() == forge.game.spellability.AlternativeCost.Plotted)).findFirst().orElse(null);
                System.out.println("TRACE defer-"+plot+"-"+step+"|"+game.getStack().size()+"|"+p.getCardsIn(ZoneType.Hand).size()+"|"+exiled.isFaceDown()+"/"+exiled.isForetold()+"/"+exiled.isPlotted()+"|"+(play!=null)+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
                if (step==(plot?2:1)) {
                    if (play==null || !((PlayerControllerAi)p.getController()).playWithRollback(play,null)) throw new AssertionError("later cast "+name);
                    Card spell = game.getStack().peekAbility().getHostCard();
                    System.out.println("TRACE defer-stack-"+plot+"|"+spell.getName()+"|"+spell.isFaceDown()+"/"+spell.isForetold()+"/"+spell.isPlotted()+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
                    game.getStack().resolveStack(); finishSpyAction(game);
                    System.out.println("TRACE defer-resolved-"+plot+"|"+p.getCardsIn(ZoneType.Hand).size()+"|"+p.getCardsIn(ZoneType.Exile).size()+"|"+p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count()+"|"+p.getCardsIn(ZoneType.Graveyard).size()+"|"+(plot?p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).findFirst().orElseThrow():p.getCardsIn(ZoneType.Graveyard).getFirst()).isForetold());
                }
            }
        }
    }
    private void runMonstrosity() {
        for (String modifier : List.of("normal", "Solemnity", "Corpsejack Menace")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card lion = addCard("Fleecemane Lion", p);
            if (!modifier.equals("normal")) addCard(modifier, p);
            addCards("Plains", 5, p); addCards("Forest", 5, p);
            SpellAbility opposing = addCardToZone("Shock", q, ZoneType.Hand).getFirstSpellAbility();
            opposing.setActivatingPlayer(q);
            moveToMain2(game, p);
            for (int step=0; step<5; step++) {
                if (step==1 || step==2) {
                    SpellAbility ab = lion.getSpellAbilities().stream().filter(sa -> sa.hasParam("Monstrosity")).findFirst().orElseThrow().copy();
                    ab.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(ab, null)) throw new AssertionError(modifier);
                } else if (step>2) {
                    game.getStack().resolveStack(); finishSpyAction(game);
                }
                System.out.println("TRACE monstrosity-"+modifier+"-"+step+"|"+game.getStack().size()+"|"+lion.isMonstrous()+"|"+lion.getCounters(forge.game.card.CounterEnumType.P1P1)+"|"+lion.getAmountOfKeyword(forge.game.keyword.Keyword.HEXPROOF)+"/"+lion.getAmountOfKeyword(forge.game.keyword.Keyword.INDESTRUCTIBLE)+"|"+opposing.canTarget(lion));
            }
        }
    }
    private void runEquipmentKeywords() {
        for (String gear : List.of("Whispersilk Cloak","Lightning Greaves","Swiftfoot Boots")) {
            Game game = initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card a=addCard("Runeclaw Bear",p), b=addCard("Grizzly Bears",p);
            Card blocker=addCard("Hill Giant",q), equipment=addCard(gear,p);
            addCards("Plains",4,p);
            SpellAbility own=addCardToZone("Shock",p,ZoneType.Hand).getFirstSpellAbility();
            SpellAbility opposing=addCardToZone("Shock",q,ZoneType.Hand).getFirstSpellAbility();
            own.setActivatingPlayer(p); opposing.setActivatingPlayer(q);
            moveToMain2(game,p);
            for (int step=0;step<3;step++) {
                if (step>0) {
                    final Card target = step==1?a:b;
                    SpellAbility equip=equipment.getSpellAbilities().stream().filter(sa->sa.getApi()==forge.game.ability.ApiType.Attach).findFirst().orElseThrow();
                    equip.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(equip, sa->sa.getTargets().add(target))) throw new AssertionError(gear);
                    game.getStack().resolveStack(); finishSpyAction(game);
                }
                System.out.println("TRACE equipped-"+gear+"-"+step+"|"+a.getAmountOfKeyword(forge.game.keyword.Keyword.SHROUD)+"|"+a.hasKeyword(forge.game.keyword.Keyword.HASTE)+"|"+own.canTarget(a)+"/"+opposing.canTarget(a)+"|"+forge.game.combat.CombatUtil.canBlock(a,blocker));
            }
        }
    }
    private void runReturnSpell() {
        for (int mode=0;mode<3;mode++) {
            Game game=initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            String name=mode==0?"Shock":mode==1?"Skull Fracture":"Banefire";
            addCards(mode==1?"Swamp":"Mountain",mode==0?1:mode==1?4:6,p);
            addCards("Island",2,q);
            Card card=addCardToZone(name,p,mode==1?ZoneType.Graveyard:ZoneType.Hand);
            Card response=addCardToZone("Unsubstantiate",q,ZoneType.Hand);
            moveToMain2(game,p);
            SpellAbility spell = mode==1 ? card.getAllPossibleAbilities(p,false).stream().filter(SpellAbility::isFlashback).findFirst().orElseThrow() : card.getFirstSpellAbility();
            spell.setActivatingPlayer(p);
            if (mode==2) spell.setXManaCostPaid(5);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(spell,sa->sa.getTargets().add(q))) throw new AssertionError("target spell");
            Card stackCard=game.getStack().peekAbility().getHostCard();
            for (int step=0;step<3;step++) {
                if (step==1 && !cast(response,q,sa->sa.getTargets().add(stackCard))) throw new AssertionError("return spell");
                if (step==2) {game.getStack().resolveStack();finishSpyAction(game);}
                System.out.println("TRACE return-spell-"+mode+"-"+step+"|"+state(p)+"|"+state(q)+"|"+names(p.getCardsIn(ZoneType.Exile))+"|"+game.getStack().size());
            }
        }
    }
    private void runMaze() {
        for (int scenario=0; scenario<4; scenario++) {
            int blocked = scenario % 2;
            boolean useMaze = scenario < 2;
            Game game=initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card attacker=addCard("Hill Giant",p), maze=addCard("Maze of Ith",q), blocker=addCard("Hill Giant",q);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DECLARE_ATTACKERS,p);
            forge.game.combat.Combat combat=new forge.game.combat.Combat(p);
            game.getPhaseHandler().setCombat(combat);
            combat.addAttacker(attacker,q);
            attacker.setTapped(true);
            SpellAbility prevent=maze.getSpellAbilities().stream().filter(sa->sa.getApi()==forge.game.ability.ApiType.Untap).findFirst().orElseThrow();
            prevent.setActivatingPlayer(q);
            if (useMaze && !((PlayerControllerAi)q.getController()).playWithRollback(prevent,sa->sa.getTargets().add(attacker))) throw new AssertionError("Maze activation");
            for (int step=0;step<3;step++) {
                if (step==1 && useMaze) {game.getStack().resolveStack(); finishSpyAction(game);}
                if (step==2) {
                    if (blocked==1) combat.addBlocker(attacker,blocker);
                    combat.setBlocked(attacker,blocked==1);
                    combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
                    game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE,p,false);
                    combat.assignCombatDamage(false); combat.dealAssignedDamage(); finishSpyAction(game);
                }
                if (!useMaze) {
                    if (step == 2) System.out.println("TRACE maze-control-"+blocked+"|"+q.getLife()+"|"+names(p.getCreaturesInPlay())+"|"+names(q.getCreaturesInPlay()));
                    continue;
                }
                System.out.println("TRACE maze-"+blocked+"-"+step+"|"+attacker.isTapped()+"|"+maze.isTapped()+"|"+q.getLife()+"|"+attacker.getDamage()+"/"+blocker.getDamage()+"|"+names(q.getCardsIn(ZoneType.Command))+"|"+game.getStack().size());
            }
        }
    }
    private void runBounceLands() {
        for (int mode=0;mode<2;mode++) {
            Game game=initAndCreateGame();
            Player ai=game.getPlayers().get(1);
            if (mode==1) addCard("Forest",ai);
            Card land=addCardToZone("Simic Growth Chamber",ai,ZoneType.Hand);
            moveToMain2(game,ai);
            ai.playLand(land,null);
            finishSpyAction(game);
            for (int step=0;step<2;step++) {
                if (step==1) { game.getStack().resolveStack(); finishSpyAction(game); }
                System.out.println("TRACE bounceland-"+mode+"-"+step+"|"+state(ai)+"|"+names(ai.getCardsIn(ZoneType.Battlefield))+"|"+game.getStack().size());
            }
        }
    }

    private void runUrzaLands() {
        for (int complete=0;complete<2;complete++) {
            Game game=initAndCreateGame();
            Player ai=game.getPlayers().get(1), opp=game.getPlayers().get(0);
            List<Card> lands=new ArrayList<>();
            lands.add(addCard("Urza's Tower",ai)); lands.add(addCard("Urza's Mine",ai));
            addCard("Urza's Power Plant",opp);
            if (complete==1) lands.add(addCard("Urza's Power Plant",ai));
            moveToMain2(game,ai);
            for (Card land : lands) {
                SpellAbility mana=land.getManaAbilities().get(0);
                mana.setActivatingPlayer(ai);
                if (!((PlayerControllerAi)ai.getController()).playWithRollback(mana,null)) throw new AssertionError("Urza land failed");
                System.out.println("TRACE urza-"+complete+"-"+land.getName()+"|"+ai.getManaPool().totalMana()+"|"+land.isTapped()+"|"+game.getStack().size());
            }
        }
    }

    private void runCardCollection() {
        Game game = initAndCreateGame();
        for (Player p : game.getPlayers()) {
            addCardToZone("Grizzly Bears", p, ZoneType.Hand);
            addCardToZone("Forest", p, ZoneType.Hand);
            addCardToZone("Serra Angel", p, ZoneType.Library);
            addCardToZone("Forest", p, ZoneType.Library);
            addCardToZone("Lord of Atlantis", p, ZoneType.Graveyard);
            addCardToZone("Tranquil Cove", p, ZoneType.Exile);
            addCard("Grizzly Bears", p);
            addCard("Command Tower", p);
        }
        List<String> ordered = new ArrayList<>();
        for (Card c : game.getCardsInGame()) {
            if (c.getZone().getZoneType() == ZoneType.Command) continue;
            ordered.add((c.getOwner() == game.getPlayers().get(0) ? "a:" : "b:") + c.getName());
        }
        System.out.println("TRACE card-collection|" + String.join(",", ordered));
    }
    private void runSpellTaxes() {
        for (int setup = 0; setup < 4; setup++) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            for (Player side : game.getPlayers()) { side.setLife(20, null); fillLibrary(side, 5); }
            addCard("Grand Arbiter Augustin IV", setup == 0 || setup == 3 ? p : q);
            if (setup == 3) addCard("Sphere of Resistance", q);
            int lands = new int[] {2, 3, 4, 3}[setup];
            addCards("Island", lands, p);
            Card divination = addCardToZone("Divination", p, ZoneType.Hand);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            finishSpyAction(game);
            boolean played = cast(divination, p, null);
            for (int step = 0; step < 2; step++) {
                if (step > 0 && played) { game.getStack().resolveStack(); finishSpyAction(game); }
                System.out.println("TRACE spell-tax-" + setup + "-" + step + "|" + played + "|" + state(p) + "|" + game.getStack().size());
            }
        }
    }

    private void runMonarch() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) { player.setLife(20, null); fillLibrary(player, 4); }
        Card throne = addCard("Throne of the High City", p);
        addCards("Swamp", 4, p);
        Card bear = addCard("Grizzly Bears", q);
        bear.setSickness(false);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        finishSpyAction(game);
        game.getAction().becomeMonarch(q, null);
        SpellAbility crown = throne.getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == forge.game.ability.ApiType.BecomeMonarch).findFirst().orElseThrow();
        crown.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(crown, null)) throw new AssertionError("crown");
        for (int i = 0; i < 5; i++) {
            if (i == 1 || i == 3) {
                game.getStack().resolveStack();
                finishSpyAction(game);
            } else if (i == 2) {
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.END_OF_TURN, p);
                game.getTriggerHandler().resetActiveTriggers();
                game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,
                        forge.game.ability.AbilityKey.mapFromPlayer(p), false);
                finishSpyAction(game);
            } else if (i == 4) {
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.COMBAT_DAMAGE, q);
                forge.game.combat.Combat combat = new forge.game.combat.Combat(q);
                game.getPhaseHandler().setCombat(combat);
                combat.addAttacker(bear, p);
                combat.setBlocked(bear, false);
                combat.assignCombatDamage(false);
                combat.dealAssignedDamage();
                finishSpyAction(game);
                game.getStack().resolveStack();
                finishSpyAction(game);
            }
            System.out.println("TRACE monarch-" + i + "|" + (game.getMonarch() == p ? "p" : "q")
                    + "|" + state(p) + "|" + game.getStack().size());
        }
    }
    private void runCombatRisk() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1), foe = game.getPlayers().get(0);
        ai.setTeam(0); foe.setTeam(1);
        foe.setLife(20, null);
        addCard("Island", ai); addCards("Runeclaw Bear", 3, foe);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, ai);
        var cfg = new forge.ai.simulation.FlatMonteCarloPicker.Config();
        for (int life : new int[]{3,8,20}) {
            ai.setLife(life, null);
            List<String> values = new ArrayList<>();
            for (int weight : new int[]{0,50,100}) {
                cfg.riskWeightPercent = weight;
                values.add(forge.ai.simulation.FlatMonteCarloPicker.riskAdjustment(ai,cfg) + "/" +
                    forge.ai.simulation.FlatMonteCarloPicker.riskAdjustment(foe,cfg));
            }
            System.out.println("TRACE combat-risk-" + life + "|" + String.join(",",values));
        }
    }

    private void runCreatureScores() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1);
        List<String> scores = new ArrayList<>();
        for (String name : new String[]{"Hill Giant", "Serra Angel", "Llanowar Elves", "Cinder Elemental",
                "Darksteel Myr", "Ant Queen", "Fencing Ace", "Ajani's Sunstriker", "Wall of Stone", "Bastion Inventor", "Kitchen Finks", "Strangleroot Geist"}) {
            Card c = addCard(name, p);
            scores.add(name + "=" + ComputerUtilCard.evaluateCreature(c));
        }
        System.out.println("TRACE creature-scores|" + String.join(",", scores));
    }

    private void runCounterReplacements() {
        Game game = initAndCreateGame();
        Player ai = game.getPlayers().get(1);
        for (Player p : game.getPlayers()) { p.setLife(20, null); fillLibrary(p, 8); }
        addCard("Grumgully, the Generous", ai);
        addCards("Forest", 20, ai);
        addCards("Swamp", 2, ai);
        addCards("Island", 2, ai);
        for (String name : List.of("Mowu, Loyal Companion", "Corpsejack Menace", "Doubling Season",
                                   "Kalonian Hydra", "Thriving Turtle", "Call the Scions")) {
            Card spell = addCardToZone(name, ai, ZoneType.Hand);
            if (!cast(spell, ai, null)) throw new AssertionError("cast " + name);
            game.getStack().resolveStack();
            game.getStack().addAllTriggeredAbilitiesToStack();
            while (!game.getStack().isEmpty()) {
                game.getStack().resolveStack();
                game.getStack().addAllTriggeredAbilitiesToStack();
            }
            List<String> permanents = new ArrayList<>();
            for (Card c : ai.getCardsIn(ZoneType.Battlefield)) {
                if (c.isCreature()) permanents.add(c.getName() + "=" + c.getCounters(forge.game.card.CounterEnumType.P1P1));
            }
            Collections.sort(permanents);
            System.out.println("TRACE counters-" + name + "|" + ai.getCounters(forge.game.card.CounterEnumType.ENERGY)
                + "|" + String.join(",", permanents));
        }
    }

    private void runCounterMatrix() {
        for (String name : List.of("Kalonian Hydra", "Mowu, Loyal Companion", "Thriving Turtle")) {
            for (int mask = 0; mask < 8; mask++) {
                Game game = initAndCreateGame();
                Player p = game.getPlayers().get(1);
                int bit = 1;
                for (String source : List.of("Grumgully, the Generous", "Corpsejack Menace", "Doubling Season")) {
                    if ((mask & bit) != 0) addCard(source,p);
                    bit <<= 1;
                }
                addCards("Forest", 7,p); addCard("Island",p);
                Card spell = addCardToZone(name,p,ZoneType.Hand);
                if (!cast(spell,p,null)) throw new AssertionError(name);
                game.getStack().resolveStack();
                game.getStack().addAllTriggeredAbilitiesToStack();
                while (!game.getStack().isEmpty()) game.getStack().resolveStack();
                Card body = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
                System.out.println("TRACE replacement-order-" + name + "-" + mask + "|" + body.getCounters(forge.game.card.CounterEnumType.P1P1));
            }
        }
    }

    private void runReanimation() {
        for (int targets = 0; targets <= 2; targets++) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), foe = game.getPlayers().get(0);
            for (Player player : game.getPlayers()) { player.setLife(20, null); fillLibrary(player, 1); }
            addCards("Swamp", 6,p); addCard("Swamp",foe); addCard("Grumgully, the Generous",p);
            Card a = addCardToZone("Corpsejack Menace", p, ZoneType.Graveyard);
            Card b = addCardToZone("Conclave Mentor", p, ZoneType.Graveyard);
            Card ever = addCardToZone("Ever After", p, ZoneType.Hand);
            int count = targets;
            if (!cast(ever,p,sa -> {
                sa.resetTargets();
                if (count >= 1) sa.getTargets().add(a);
                if (count == 2) sa.getTargets().add(b);
            })) throw new AssertionError("Ever After");
            if (targets > 0) {
                Card cremate = addCardToZone("Cremate", foe, ZoneType.Hand);
                if (!cast(cremate,foe,sa -> sa.getTargets().add(a))) throw new AssertionError("Cremate");
            }
            while (!game.getStack().isEmpty()) game.getStack().resolveStack();
            Card mentor = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Conclave Mentor")).findFirst().orElse(null);
            int mentorCounters = mentor == null ? -1 : mentor.getCounters(forge.game.card.CounterEnumType.P1P1);
            String bottom = p.getCardsIn(ZoneType.Library).getLast().getName();
            System.out.println("TRACE reanimate-" + targets + "|" + names(p.getCardsIn(ZoneType.Graveyard)) + "|" +
                names(p.getCardsIn(ZoneType.Exile)) + "|" + mentorCounters + "|" + bottom.equals("Ever After") + "|" + foe.getCardsIn(ZoneType.Hand).size());
        }
    }

    private void runProliferate() {
        for (int[] setup : List.of(new int[]{0,0,0}, new int[]{1,0,0}, new int[]{2,1,0},
                new int[]{1,2,1}, new int[]{4,0,0}, new int[]{0,1,9})) {
            int bears=setup[0], energy=setup[1], poison=setup[2];
            Game game=initAndCreateGame();
            Player ai=game.getPlayers().get(1), foe=game.getPlayers().get(0);
            ai.setTeam(0); foe.setTeam(1);
            for (Player p : game.getPlayers()) { p.setLife(20,null); fillLibrary(p,4); }
            Card land=addCard("Karn's Bastion",ai);
            addCards("Wastes",4,ai); addCards("Island",2,ai);
            for (int i=0;i<bears;i++) addCard("Runeclaw Bear",ai).setCounters(forge.game.card.CounterEnumType.P1P1,1);
            ai.setCounters(forge.game.card.CounterEnumType.ENERGY,energy);
            foe.setCounters(forge.game.card.CounterEnumType.POISON,poison);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2,ai);
            game.getAction().checkStateEffects(true);
            SpellAbility activate=findSAWithPrefix(land,"{4}, {T}: Proliferate");
            boolean willing=SpellApiToAi.Converter.get(forge.game.ability.ApiType.Proliferate).canPlayWithSubs(ai,activate).willingToPlay();
            Card plan=addCardToZone("Contentious Plan",ai,ZoneType.Hand);
            if(!cast(plan,ai,null)) throw new AssertionError("Contentious Plan");
            game.getStack().resolveStack();
            int total=0;
            for(Card c:ai.getCardsIn(ZoneType.Battlefield)) total+=c.getCounters(forge.game.card.CounterEnumType.P1P1);
            System.out.println("TRACE proliferate-" + bears + "-" + energy + "-" + poison + "|" + willing + "|" + total + "|" +
                ai.getCounters(forge.game.card.CounterEnumType.ENERGY) + "|" + foe.getCounters(forge.game.card.CounterEnumType.POISON) + "|" + ai.getCardsIn(ZoneType.Hand).size());
        }
    }

    private void runCounterDamage() {
        for (int setup = 0; setup < 5; setup++) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            for (Player player : game.getPlayers()) { player.setLife(20,null); fillLibrary(player,1); }
            if (setup == 2 || setup == 3) addCard("Doubling Season",q);
            if (setup == 0 || setup == 3) addCard("Winding Constrictor",q);
            forge.game.combat.Combat combat = new forge.game.combat.Combat(p);
            game.getPhaseHandler().setCombat(combat);
            if (setup == 0) {
                for (String name : List.of("Glistener Elf","Bilious Skulldweller")) {
                    Card a = addCard(name,p);
                    combat.addAttacker(a,q);
                    combat.setBlocked(a,false);
                }
            } else {
                Card a=addCard(setup==4?"Glistener Elf":"Sickle Ripper",p);
                Card b=addCard(setup==4?"Darksteel Myr":"Wall of Stone",q);
                combat.addAttacker(a,q);
                combat.addBlocker(a,b);
                combat.setBlocked(a,true);
            }
            combat.orderBlockersForDamageAssignment();
            combat.orderAttackersForDamageAssignment();
            combat.assignCombatDamage(false);
            combat.dealAssignedDamage();
            game.getAction().checkStateEffects(true);
            int minus=0, marked=0;
            for (Card c:q.getCardsIn(ZoneType.Battlefield)) {
                minus+=c.getCounters(forge.game.card.CounterEnumType.M1M1); marked+=c.getDamage();
            }
            System.out.println("TRACE counter-damage-" + setup + "|" + q.getLife() + "|" + q.getCounters(forge.game.card.CounterEnumType.POISON)
                + "|" + minus + "|" + marked + "|" + names(q.getCardsIn(ZoneType.Graveyard)));
        }
    }

    private void runDredge() {
        int[][] cases = {{12,1}, {8,1}, {1,1}, {13,2}, {9,2}, {3,2}};
        String[] dredgers = {"Dakmor Salvage", "Greater Mossdog", "Greater Mossdog",
                             "Dakmor Salvage", "Greater Mossdog", "Dakmor Salvage"};
        for (int i = 0; i < cases.length; i++) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            addCardToZone(dredgers[i], p, ZoneType.Graveyard);
            for (int n=0; n<cases[i][0]; n++) addCardToZone("Forest", p, ZoneType.Library);
            g.getAction().checkStateEffects(true);
            p.drawCards(cases[i][1]);
            System.out.println("TRACE dredge-" + i + "|" + p.getCardsIn(ZoneType.Library).size() + "|"
                + names(p.getCardsIn(ZoneType.Hand)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)));
        }
    }

    private void runMillReturn() {
        for (String spellName : List.of("Tome Scour", "Thought Scour", "Mental Note")) {
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            for (Player who : g.getPlayers()) who.setLife(20,null);
            addCardToZone("Narcomoeba",p,ZoneType.Library);
            for (int i=0; i<7; i++) addCardToZone("Forest",p,ZoneType.Library);
            fillLibrary(q,4);
            addCard("Island",p);
            Card spell = addCardToZone(spellName,p,ZoneType.Hand);
            g.getAction().checkStateEffects(true);
            if (!cast(spell,p,spellName.equals("Mental Note") ? null : sa -> sa.getTargets().add(p)))
                throw new AssertionError(spellName);
            g.getStack().resolveStack();
            g.getStack().addAllTriggeredAbilitiesToStack();
            for (int step=0; step<2; step++) {
                System.out.println("TRACE mill-return-"+spellName+"-"+step+"|"+p.getCardsIn(ZoneType.Library).size()+"|"
                    +names(p.getCardsIn(ZoneType.Hand))+"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"
                    +names(p.getCardsIn(ZoneType.Battlefield))+"|"+g.getStack().size());
                while (!g.getStack().isEmpty()) g.getStack().resolveStack();
            }
        }
    }

    private long runDredgeSequence() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(0); q.setTeam(1);
        for (Player who : g.getPlayers()) who.setLife(20,null);
        g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        addCardToZone("Narcomoeba",p,ZoneType.Library);
        addCardToZone("Greater Mossdog",p,ZoneType.Library);
        for (int i=0; i<12; i++) addCardToZone("Forest",p,ZoneType.Library);
        fillLibrary(q,8);
        addCards("Island",4,p);
        Card scour=addCardToZone("Thought Scour",p,ZoneType.Hand);
        Card draw=addCardToZone("Divination",p,ZoneType.Hand);
        g.getAction().checkStateEffects(true);
        long start=System.nanoTime();
        if (!cast(scour,p,sa -> sa.getTargets().add(p))) throw new AssertionError("Thought Scour");
        g.getStack().resolveStack();
        g.getStack().addAllTriggeredAbilitiesToStack();
        while (!g.getStack().isEmpty()) g.getStack().resolveStack();
        if (!cast(draw,p,null)) throw new AssertionError("Divination");
        g.getStack().resolveStack();
        long elapsed=System.nanoTime()-start;
        if (p.getCardsIn(ZoneType.Library).size()!=7 || !names(p.getCardsIn(ZoneType.Hand)).equals("Forest,Forest,Greater Mossdog")
            || !names(p.getCardsIn(ZoneType.Graveyard)).equals("Divination,Forest,Forest,Forest,Thought Scour")
            || !names(p.getCardsIn(ZoneType.Battlefield)).equals("Island,Island,Island,Island,Narcomoeba")
            || !g.getStack().isEmpty()) throw new AssertionError("dredge sequence final state: "+state(p));
        return elapsed;
    }

    private void runDredgeScore() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1);
        String[] names = {"Stinkweed Imp", "Golgari Grave-Troll", "Life from the Loam", "Bridge from Below",
            "Narcomoeba", "Prized Amalgam", "Ichorid", "Faithless Looting", "Cathartic Reunion", "Swamp"};
        int[] counts = {4,4,3,4,4,4,4,4,4,12};
        for (int i=0; i<counts.length; i++) {
            for (int n=0; n<counts[i]; n++) addCardToZone(names[i], p, ZoneType.Library);
        }
        var plan = forge.ai.simulation.DeckPlan.forSetting("auto",p).combos;
        int base = plan.term(p);
        String[] cards = {"Narcomoeba", "Bridge from Below", "Stinkweed Imp", "Golgari Grave-Troll",
                          "Golgari Grave-Troll", "Breakthrough", "Lion's Eye Diamond"};
        for (int i=0; i<cards.length; i++) {
            addCardToZone(cards[i], p, i<4 ? ZoneType.Graveyard : ZoneType.Hand);
            System.out.println("TRACE dredge-value-"+i+"|"+(plan.term(p)-base));
        }
    }

    private void runDiamondLine() {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        for (Player who : game.getPlayers()) who.setLife(20,null);
        p.setTeam(0); q.setTeam(1); fillLibrary(q,8);
        for (String name : new String[]{"Narcomoeba","Greater Mossdog","Forest","Forest","Forest","Forest"}) addCardToZone(name,p,ZoneType.Library);
        for (int i=0;i<16;i++) addCardToZone("Forest",p,ZoneType.Library);
        for (int i=0;i<4;i++) {
            addCardToZone("Mental Note",p,ZoneType.Library);
            addCardToZone("Greater Mossdog",p,ZoneType.Library);
        }
        addCard("Island",p); addCard("Lion's Eye Diamond",p);
        addCardToZone("Golgari Grave-Troll",p,ZoneType.Hand);
        Card breakthrough=addCardToZone("Breakthrough",p,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        game.getAction().checkStateEffects(true);
        var plan=forge.ai.simulation.DeckPlan.forSetting("auto",p).combos;
        if (!cast(breakthrough,p,null)) throw new AssertionError("Breakthrough");
        var crack=forge.ai.simulation.DredgeLine.response(p,plan);
        if (crack==null || !((PlayerControllerAi)p.getController()).playWithRollback(crack,null))
            throw new AssertionError("Diamond response");
        for (int step=0;step<3;step++) {
            StringBuilder pool = new StringBuilder();
            for (byte color : forge.card.MagicColor.WUBRG) pool.append(p.getManaPool().getAmountOfColor(color));
            System.out.println("TRACE diamond-"+step+"|"+p.getCardsIn(ZoneType.Library).size()+"|"+names(p.getCardsIn(ZoneType.Hand))
                +"|"+names(p.getCardsIn(ZoneType.Graveyard))+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+game.getStack().size()+"|"+pool);
            if (!game.getStack().isEmpty()) game.getStack().resolveStack();
            game.getStack().addAllTriggeredAbilitiesToStack();
        }
    }
    private void runTrollEntry() {
        for (int mode=0; mode<5; mode++) {
            Game game=initAndCreateGame(); Player p=game.getPlayers().get(1);
            for (Player who: game.getPlayers()) {who.setLife(20,null);fillLibrary(who,1);}
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            addCards("Forest",5,p);addCards("Swamp",2,p);
            addCardToZone("Mountain",p,ZoneType.Graveyard);
            Card bear=addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
            Card troll=addCardToZone("Golgari Grave-Troll",p,mode==0?ZoneType.Hand:ZoneType.Graveyard);
            int order=mode;
            if (mode==4) addCard("Corpsejack Menace",p);
            if (mode==0) { if (!cast(troll,p,null)) throw new AssertionError("troll cast"); }
            else {
                Card spell=addCardToZone(mode==1?"Zombify":"Ever After",p,ZoneType.Hand);
                if (!cast(spell,p,sa -> {
                    sa.resetTargets();
                    if (order==2) sa.getTargets().add(bear);
                    sa.getTargets().add(troll);
                    if (order>=3) sa.getTargets().add(bear);
                })) throw new AssertionError("troll reanimation");
            }
            game.getStack().resolveStack();
            Card body=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals("Golgari Grave-Troll")).findFirst().orElseThrow();
            System.out.println("TRACE troll-entry-"+mode+"|"+body.getCounters(forge.game.card.CounterEnumType.P1P1)+"|"+names(p.getCardsIn(ZoneType.Graveyard)));
        }
    }

    private void runManaFlashback() {
        for (int mode = 0; mode < 3; mode++) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            for (Player who : game.getPlayers()) { who.setLife(20, null); fillLibrary(who, 4); }
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            addCards(mode == 2 ? "Mountain" : "Island", 3, p);
            addCards("Island", 2, opp);
            Card host = addCardToZone(mode == 2 ? "Faithless Looting" : "Think Twice", p, ZoneType.Graveyard);
            game.getAction().checkStateEffects(true);
            SpellAbility flashback = null;
            for (SpellAbility sa : host.getAllPossibleAbilities(p, false)) if (sa.isFlashback()) flashback = sa;
            if (flashback == null) throw new AssertionError("missing flashback");
            flashback.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(flashback, null)) throw new AssertionError("flashback payment");
            for (int step = 0; step < 2; step++) {
                System.out.println("TRACE flashback-" + mode + "-" + step + "|" + state(p) + "|"
                    + p.getCardsIn(ZoneType.Library).size() + "|" + names(p.getCardsIn(ZoneType.Exile)) + "|" + game.getStack().size());
                if (step == 0) {
                    if (mode == 1) {
                        SpellAbility target = game.getStack().peekAbility();
                        Card counter = addCardToZone("Counterspell", opp, ZoneType.Hand);
                        if (!cast(counter, opp, sa -> sa.getTargets().add(target))) throw new AssertionError("counter flashback");
                    }
                    while (!game.getStack().isEmpty()) game.getStack().resolveStack();
                }
            }
        }
    }
    private void runSavingPlays() {
        for (boolean protect : List.of(false, true)) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            for (Player who : game.getPlayers()) { who.setLife(20, null); fillLibrary(who, 4); }
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, opp);
            addCard("Mountain", opp); addCard("Swamp", p);
            Card source = addCardToZone(protect ? "Mother of Runes" : "Drudge Skeletons", p, ZoneType.Battlefield);
            source.setSickness(false);
            Card victim = protect ? addCardToZone("Grizzly Bears", p, ZoneType.Battlefield) : source;
            Card bolt = addCardToZone("Lightning Bolt", opp, ZoneType.Hand);
            game.getAction().checkStateEffects(true);
            if (!cast(bolt, opp, sa -> sa.getTargets().add(victim))) throw new AssertionError("missing burn");
            SpellAbility response = source.getSpellAbilities().stream()
                .filter(sa -> sa.isActivatedAbility() && !sa.isManaAbility()).findFirst().orElseThrow();
            response.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(response,
                    protect ? sa -> {sa.resetTargets(); sa.getTargets().add(victim);} : null)) throw new AssertionError("saving response");
            for (int step = 0; step < 3; step++) {
                System.out.println("TRACE save-" + protect + "-" + step + "|" + state(p) + "|"
                    + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + victim.getDamage() + "|" + game.getStack().size());
                if (!game.getStack().isEmpty()) {
                    game.getStack().resolveStack();
                    game.getAction().checkStateEffects(true);
                }
            }
        }
    }

    private void runNamedDiscard() {
        for (boolean revealed : List.of(false, true)) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            for (Player who : game.getPlayers()) who.setLife(20, null);
            fillLibrary(p, 4);
            addCards("Swamp", 1, p);
            for (int i = 0; i < 4; i++) addCardToZone("Counterspell", opp, ZoneType.Library);
            Card bolt = addCardToZone("Lightning Bolt", opp, ZoneType.Hand);
            addCardToZone("Lightning Bolt", opp, ZoneType.Hand);
            addCardToZone("Island", opp, ZoneType.Hand);
            if (revealed) AiCardMemory.rememberCard(p, bolt, AiCardMemory.MemorySet.REVEALED_CARDS);
            Card therapy = addCardToZone("Cabal Therapy", p, ZoneType.Hand);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            game.getAction().checkStateEffects(true);
            if (!cast(therapy, p, sa -> {
                for (SpellAbility a = sa; a != null; a = a.getSubAbility()) {
                    if (a.getApi() == forge.game.ability.ApiType.Discard && a.usesTargeting()) {
                        a.resetTargets(); a.getTargets().add(opp);
                    }
                }
            })) throw new AssertionError("Cabal Therapy cast");
            String named = NamedDiscard.chooseName(p, game.getStack().peekAbility(), "Card.nonLand");
            game.getStack().resolveStack();
            boolean logged = game.getGameLog().getLogEntriesForVerbosity(forge.game.GameLogVerbosity.MEDIUM)
                .stream().anyMatch(entry -> entry.message().contains("names " + named));
            System.out.println("TRACE named-discard-" + revealed + "|" + named + "|" + names(opp.getCardsIn(ZoneType.Hand))
                + "|" + names(opp.getCardsIn(ZoneType.Graveyard)) + "|" + logged);
        }
    }

    private void runDiscardCosts() {
        for (String name : List.of("Cathartic Reunion", "Tormenting Voice", "Thrill of Possibility")) {
            for (boolean countered : List.of(false, true)) {
                Game game = initAndCreateGame();
                Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
                for (Player who : game.getPlayers()) { who.setLife(20, null); fillLibrary(who, 6); }
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
                addCards("Mountain", 2, p); addCards("Island", 2, opp);
                Card spell = addCardToZone(name, p, ZoneType.Hand);
                addCardToZone("Swamp", p, ZoneType.Hand);
                if (name.equals("Cathartic Reunion")) addCardToZone("Island", p, ZoneType.Hand);
                game.getAction().checkStateEffects(true);
                if (!cast(spell, p, null)) throw new AssertionError("discard as cost for " + name);
                for (int step=0; step<2; step++) {
                    System.out.println("TRACE discard-cost-" + name + "-" + countered + "-" + step + "|" + state(p)
                        + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size());
                    if (step == 0) {
                        if (countered) {
                            SpellAbility target = game.getStack().peekAbility();
                            Card counter = addCardToZone("Counterspell", opp, ZoneType.Hand);
                            if (!cast(counter, opp, sa -> sa.getTargets().add(target))) throw new AssertionError("counter discard spell");
                        }
                        while (!game.getStack().isEmpty()) game.getStack().resolveStack();
                    }
                }
            }
        }
    }

    private void spyState(String step, Game game, Player p) {
        System.out.println("TRACE spy-" + step + "|" + p.getCardsIn(ZoneType.Library).size() + "|"
            + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)) + "|"
            + names(p.getCardsIn(ZoneType.Exile)) + "|" + game.getStack().size() + "|" + p.hasWon());
    }
    void finishSpyAction(Game game) {
        game.getAction().checkStateEffects(true);
        if (!game.isGameOver()) game.getStack().addAllTriggeredAbilitiesToStack();
    }
    private void doomsdayState(Game game, Player p, String action) {
        List<String> top = new ArrayList<>();
        if (p.getCardsIn(ZoneType.Library).size() <= 5)
            for (Card c : p.getCardsIn(ZoneType.Library)) top.add(c.getName());
        System.out.println("TRACE doomsday-" + action + "|" + p.getLife() + "|" +
            p.getCardsIn(ZoneType.Library).size() + "|" + String.join(",", top) + "|" +
            names(p.getCardsIn(ZoneType.Hand)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)) + "|" +
            p.getCardsIn(ZoneType.Exile).size() + "|" + p.hasWon());
    }
    private void doomsdayTurn() {
        Game game = initAndCreateGame();
        game.AI_FLAT_MONTE_CARLO = true;
        game.AI_TIMEOUT = 10;
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        p.setLife(20,null); opp.setLife(20,null); fillLibrary(opp,4);
        for (String name : List.of("Underground Sea","Underground Sea","Island","Lotus Petal")) addCard(name,p);
        for (String name : List.of("Ancestral Recall","Black Lotus","Thassa's Oracle","Counterspell","Dark Ritual",
                "Doomsday","Black Lotus","Mox Jet","Street Wraith","Dark Ritual","Dark Ritual","Island","Island","Island"))
            addCardToZone(name,p,ZoneType.Library);
        Card cut=addCardToZone("Doomsday",p,ZoneType.Hand);
        Card ritual=addCardToZone("Dark Ritual",p,ZoneType.Hand);
        addCardToZone("Street Wraith",p,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        game.getAction().checkStateEffects(true);
        if (!((PlayerControllerAi)p.getController()).getAi().deckPlan(p).combos.has(forge.ai.simulation.ComboPlan.Kind.DOOMSDAY))
            throw new AssertionError("expected a Doomsday deck");
        for (Card c : List.of(ritual,cut)) {
            if (!cast(c,p,null)) throw new AssertionError("failed to cast " + c.getName());
            while (!game.getStack().isEmpty()) {game.getStack().resolveStack();finishSpyAction(game);}
            doomsdayState(game,p,c.getName());
        }
        for (int i=0;i<12 && !p.hasWon();i++) {
            List<SpellAbility> candidates = new ArrayList<>();
            for (Card c : p.getCardsIn(ZoneType.Hand)) for (SpellAbility sa : c.getAllPossibleAbilities(p,false)) candidates.add(sa);
            SpellAbility sa=forge.ai.simulation.DoomsdayPile.sureDraw(p,candidates);
            if (sa==null) {
                // sureDraw ends with an empty library. Give both engines the same explicit final play.
                if (!p.getCardsIn(ZoneType.Library).isEmpty()) throw new AssertionError("no Doomsday play before the pile was drawn");
                Card oracle=p.getCardsIn(ZoneType.Hand).stream().filter(c->c.getName().equals("Thassa's Oracle")).findFirst().orElseThrow();
                if (!cast(oracle,p,null)) throw new AssertionError("Oracle payment failed");
                while (!game.getStack().isEmpty()) {game.getStack().resolveStack();finishSpyAction(game);}
                doomsdayState(game,p,"finish");
                break;
            }
            String name=sa.getHostCard().getName();
            if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, ability -> {
                if (ability.usesTargeting()) {ability.resetTargets();ability.getTargets().add(p);}
            })) throw new AssertionError("failed to play "+name);
            while (!game.getStack().isEmpty()) {game.getStack().resolveStack();finishSpyAction(game);}
            doomsdayState(game,p,name);
        }
        if (!p.hasWon()) throw new AssertionError("Doomsday did not win");
    }

    private void voidMirror() {
        record Scenario(String name, String spell, List<String> mana, int mirrors) {}
        for (Scenario s : List.of(
                new Scenario("free", "Mox Emerald", List.of(), 1),
                new Scenario("colored", "Sol Ring", List.of("Plains"), 1),
                new Scenario("colorless", "Sol Ring", List.of("Wastes"), 1),
                new Scenario("two-mirrors", "Mox Emerald", List.of(), 2),
                new Scenario("filter", "Storm Crow", List.of("Wastes", "Azorius Signet"), 1),
                new Scenario("as-color", "Savannah Lions", List.of("Chromatic Orrery"), 1),
                new Scenario("convoke", "Martyr's Soul", List.of("Savannah Lions", "Savannah Lions", "Savannah Lions"), 1),
                new Scenario("part-convoke", "Martyr's Soul", List.of("Plains", "Savannah Lions", "Savannah Lions"), 1))) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            for (Player player : game.getPlayers()) {
                player.setLife(20, null);
                fillLibrary(player, 4);
            }
            for (int i = 0; i < s.mirrors(); i++) addCard("Void Mirror", opponent);
            for (String source : s.mana()) addCard(source, p);
            Card spell = addCardToZone(s.spell(), p, ZoneType.Hand);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            game.getAction().checkStateEffects(true);
            if (!cast(spell, p, sa -> {})) throw new AssertionError("Void Mirror cast " + s.name());
            finishSpyAction(game);
            for (int step = 0; ; step++) {
                System.out.println("TRACE mirror-" + s.name() + "-" + step + "|" + game.getStack().size()
                    + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)));
                if (game.getStack().isEmpty()) break;
                game.getStack().resolveStack();
                finishSpyAction(game);
            }
        }
    }

    private void pactState(String tag, Game game, Player p, Player opponent) {
        long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
        long creatures = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count();
        long defenders = opponent.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count();
        System.out.println("TRACE pact-" + tag + "|" + p.getLife() + "|" + tapped + "|" + creatures +
                "|" + defenders + "|" + names(p.getCardsIn(ZoneType.Hand)) + "|" + names(p.getCardsIn(ZoneType.Graveyard)) +
                "|" + game.getStack().size() + "|" + p.hasLost());
    }
    void finishStack(Game game) {
        while (!game.getStack().isEmpty() && !game.isGameOver()) {
            game.getStack().resolveStack();
            finishSpyAction(game);
        }
    }

    private void pacts() {
        record PactCase(String mode, String spell, String land, int lands) {}
        for (PactCase s : List.of(
                new PactCase("counter", "Pact of Negation", "Island", 5),
                new PactCase("destroy", "Slaughter Pact", "Swamp", 5),
                new PactCase("tutor", "Summoner's Pact", "Forest", 5),
                new PactCase("prevent", "Intervention Pact", "Plains", 5),
                new PactCase("token", "Pact of the Titan", "Mountain", 5),
                new PactCase("unpaid", "Pact of the Titan", "Mountain", 0),
                new PactCase("fizzle", "Slaughter Pact", "Swamp", 5),
                new PactCase("stifled", "Pact of the Titan", "Island", 1))) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            p.setLife(20, null);
            opp.setLife(20, null);
            fillLibrary(opp, 4);
            for (int i = 0; i < 4; i++) addCardToZone("Plains", p, ZoneType.Library);
            addCardToZone("Grizzly Bears", p, ZoneType.Library);
            for (int i = 0; i < s.lands(); i++) addCard(s.land(), p);
            Card victim = addCard("Runeclaw Bear", opp);
            addCard("Mountain", opp);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, opp);
            Card pact = addCardToZone(s.spell(), p, ZoneType.Hand);
            Card stifle = s.mode().equals("stifled") ? addCardToZone("Stifle", p, ZoneType.Hand) : null;
            if (s.mode().equals("counter") || s.mode().equals("prevent")) {
                Card shock = addCardToZone("Shock", opp, ZoneType.Hand);
                if (!cast(shock, opp, sa -> sa.getTargets().add(p))) throw new AssertionError("Shock");
            }
            SpellAbility target = game.getStack().isEmpty() ? null : game.getStack().peekAbility();
            if (!cast(pact, p, sa -> {
                if (s.mode().equals("counter")) sa.getTargets().add(target);
                if (s.mode().equals("destroy") || s.mode().equals("fizzle")) sa.getTargets().add(victim);
            })) throw new AssertionError("cast failed " + s.mode());
            if (s.mode().equals("fizzle")) {
                addCard("Island", opp);
                Card unsummon = addCardToZone("Unsummon", opp, ZoneType.Hand);
                if (!cast(unsummon, opp, sa -> sa.getTargets().add(victim))) throw new AssertionError("Unsummon");
            }
            finishStack(game);
            pactState(s.mode() + "-resolved", game, p, opp);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, p, 2);
            game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase, forge.game.ability.AbilityKey.mapFromPlayer(p), false);
            finishSpyAction(game);
            pactState(s.mode() + "-upkeep", game, p, opp);
            if (stifle != null) {
                SpellAbility debt = game.getStack().peekAbility();
                if (!cast(stifle, p, sa -> sa.getTargets().add(debt))) throw new AssertionError("Stifle Pact trigger");
                pactState(s.mode() + "-response", game, p, opp);
            }
            finishStack(game);
            pactState(s.mode() + "-finished", game, p, opp);
        }
    }

    private long stiflenoughtSequence(String answer, boolean verbose) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1);
        for (Player player : game.getPlayers()) {
            player.setLife(20, null);
            fillLibrary(player, 4);
        }
        addCard("Island", p);
        addCard("Island", p);
        Card dread = addCardToZone("Phyrexian Dreadnought", p, ZoneType.Hand);
        if (!answer.equals("none")) addCardToZone(answer, p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        game.getAction().checkStateEffects(true);
        long start = System.nanoTime();
        if (!cast(dread, p, sa -> {})) throw new AssertionError("cast Dreadnought");
        game.getStack().resolveStack();
        finishSpyAction(game);
        SpellAbility response = forge.ai.simulation.StifleCombo.stifleOwnTrigger(p, game.getStack().peekAbility());
        if (!answer.equals("none")) {
            if (response == null || !response.getHostCard().getName().equals(answer)) throw new AssertionError(answer);
            if (!((PlayerControllerAi) p.getController()).playWithRollback(response, null))
                throw new AssertionError("pay " + answer);
            finishSpyAction(game);
        } else if (response != null) throw new AssertionError("unexpected ability counter");
        for (int step = 0; ; step++) {
            if (verbose)
                System.out.println(
                        "TRACE dreadnought-"
                                + answer
                                + "-"
                                + step
                                + "|"
                                + game.getStack().size()
                                + "|"
                                + names(p.getCardsIn(ZoneType.Battlefield))
                                + "|"
                                + state(p));
            if (game.getStack().isEmpty()) break;
            game.getStack().resolveStack();
            finishSpyAction(game);
        }
        long elapsed = System.nanoTime() - start;
        String expected = answer.equals("none") ? "Phyrexian Dreadnought" : answer;
        if (!p.getCardsIn(ZoneType.Hand).isEmpty()
                || !names(p.getCardsIn(ZoneType.Graveyard)).equals(expected)
                || p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count()
                        != (answer.equals("none") ? 1 : 2)
                || p.getCardsIn(ZoneType.Battlefield)
                                .anyMatch(c -> c.getName().equals("Phyrexian Dreadnought"))
                        == answer.equals("none")
                || !game.getStack().isEmpty())
            throw new AssertionError("unexpected final Stiflenought position");
        return elapsed;
    }

    private static String ordered(Iterable<Card> cards) {
        List<String> result = new ArrayList<>();
        for (Card c : cards) result.add(c.getName());
        return String.join(",",result);
    }

    private long selectionSequence(String spell, boolean verbose) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), other = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) player.setLife(20,null);
        fillLibrary(other,4);
        boolean counter = spell.equals("Watcher in the Mist");
        boolean entry = counter || spell.equals("Augury Owl");
        addCards("Island",counter ? 5 : 2,p);
        if (counter) addCard("Island",other);
        List<String> top = spell.equals("Brainstorm") ? List.of("Island","Island","Island") :
            spell.equals("Augury Owl") ? List.of("Air Elemental","Hill Giant","Island","Forest") : List.of("Air Elemental","Island","Mountain","Forest");
        for (String name : top) addCardToZone(name,p,ZoneType.Library);
        for (int i=0;i<9;i++) addCardToZone("Forest",p,ZoneType.Library);
        Card cantrip = addCardToZone(spell,p,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        game.getAction().checkStateEffects(true);
        long start = System.nanoTime();
        if (!cast(cantrip,p,null)) throw new AssertionError("casting " + spell);
        if (verbose) System.out.println("TRACE select-" + spell + "-cast|" + game.getStack().size() + "|" + ordered(p.getCardsIn(ZoneType.Library)));
        if (entry) {
            game.getStack().resolveStack();
            finishSpyAction(game);
            System.out.println("TRACE select-" + spell + "-entered|" + game.getStack().size() + "|" + names(p.getCreaturesInPlay()));
            if (counter) {
                SpellAbility trigger = game.getStack().peekAbility();
                if (!cast(addCardToZone("Stifle",other,ZoneType.Hand),other,sa -> sa.getTargets().add(trigger))) throw new AssertionError("Stifle selection");
            }
        }
        finishStack(game);
        long elapsed = System.nanoTime()-start;
        if (verbose) {
            System.out.println("TRACE select-" + spell + "-done|" + game.getStack().size() + "|" + ordered(p.getCardsIn(ZoneType.Library)) + "|" + names(p.getCardsIn(ZoneType.Hand)) + "|" + ordered(p.getCardsIn(ZoneType.Graveyard)) + "|" + p.getScryThisTurn() + "/" + p.getSurveilThisTurn());
        } else if (!names(p.getCardsIn(ZoneType.Hand)).equals("Island") || p.getScryThisTurn() != 1) throw new AssertionError("unexpected selection");
        return elapsed;
    }

    private void bindingSequence(boolean early) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) { player.setLife(20, null); fillLibrary(player, 4); }
        for (String land : List.of("Plains","Island","Swamp","Mountain","Forest")) addCard(land, p);
        addCard("Lone Missionary", opp);
        Card binding = addCardToZone("Leyline Binding", p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, p);
        game.getAction().checkStateEffects(true);
        if (!cast(binding, p, null)) throw new AssertionError("domain did not reduce the cost");
        for (int step = 0; ; step++) {
            System.out.println("TRACE binding-" + early + "-" + step + "|" + game.getStack().size() + "|" + state(p)
                    + "|" + names(opp.getCardsIn(ZoneType.Battlefield)) + "|" + names(opp.getCardsIn(ZoneType.Exile)) + "|" + opp.getLife());
            if ((early && step == 1) || (!early && step == 2)) {
                Card source = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Leyline Binding")).findFirst().orElseThrow();
                game.getAction().moveToHand(source, null);
            } else if (game.getStack().isEmpty()) break;
            else game.getStack().resolveStack();
            finishSpyAction(game);
        }
    }

    private void sneakSequence() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) { player.setLife(20, null); fillLibrary(player, 4); }
        Card sneak = addCard("Sneak Attack", p);
        addCard("Mountain", p);
        addCardToZone("Grizzly Bears", p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN2, p);
        game.getAction().checkStateEffects(true);
        SpellAbility enter = sneak.getSpellAbilities().stream().filter(a -> a.isActivatedAbility() && a.getApi() == forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
        enter.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(enter, null)) throw new AssertionError("Sneak Attack activation");
        for (int step = 0; ; step++) {
            boolean haste = p.getCreaturesInPlay().stream().anyMatch(c -> c.hasKeyword(forge.game.keyword.Keyword.HASTE));
            System.out.println("TRACE sneak-" + step + "|" + game.getStack().size() + "|" + haste + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + state(p));
            if (step == 1) {
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.END_OF_TURN, p);
                game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase, forge.game.ability.AbilityKey.mapFromPlayer(p), false);
            } else if (game.getStack().isEmpty()) break;
            else game.getStack().resolveStack();
            finishSpyAction(game);
        }
    }

    private long vialSequence(String mode, boolean verbose) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) {
            player.setLife(20, null);
            fillLibrary(player, 4);
        }
        Card vial = addCard("Aether Vial", p);
        Card bastion = null;
        if (mode.equals("raised-bounced")) {
            bastion = addCard("Karn's Bastion", p);
            addCards("Wastes", 4, p);
        }
        var charge = forge.game.card.CounterType.getType("CHARGE");
        vial.addCounterInternal(charge, switch (mode) { case "raised-bounced" -> 1; case "mystic" -> 4; case "sister" -> 5; default -> 2; }, p, false, null, null);
        addCardToZone(switch (mode) { case "wrong-value" -> "Hill Giant"; case "mystic" -> "Frilled Mystic"; case "sister" -> "Sister of Silence"; default -> "Grizzly Bears"; }, p, ZoneType.Hand);
        addCard("Mountain", opp);
        addCard("Island", opp);
        Card shock = addCardToZone("Shock", opp, ZoneType.Hand);
        Card stifle = mode.equals("stifled") ? addCardToZone("Stifle", opp, ZoneType.Hand) : null;
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, opp);
        game.getAction().checkStateEffects(true);
        SpellAbility enter = vial.getSpellAbilities().stream()
                .filter(a -> a.isActivatedAbility() && a.getApi() == forge.game.ability.ApiType.ChangeZone)
                .findFirst().orElseThrow();
        enter.setActivatingPlayer(p);
        long start = System.nanoTime();
        if (!cast(shock, opp, sa -> sa.getTargets().add(p))) throw new AssertionError("Shock before Vial");
        if (!((PlayerControllerAi) p.getController()).playWithRollback(enter, null)) throw new AssertionError("Vial activation");
        if (stifle != null) {
            SpellAbility target = game.getStack().peekAbility();
            if (!cast(stifle, opp, sa -> sa.getTargets().add(target))) throw new AssertionError("Stifle Vial");
        }
        if (mode.equals("raised-bounced")) {
            SpellAbility proliferate = bastion.getSpellAbilities().stream().filter(a -> a.getApi() == forge.game.ability.ApiType.Proliferate).findFirst().orElseThrow();
            proliferate.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController()).playWithRollback(proliferate, null)) throw new AssertionError("Bastion activation");
            game.getStack().resolveStack();
            finishSpyAction(game);
            if (vial.getCounters(charge) != 2) throw new AssertionError("Bastion did not add the charge counter");
            game.getAction().moveToHand(vial, null);
            finishSpyAction(game);
        }
        for (int step = 0; ; step++) {
            if (verbose) {
                String board = names(p.getCardsIn(ZoneType.Battlefield));
                System.out.println("TRACE vial-" + mode + "-" + step + "|" + game.getStack().size()
                        + "|" + game.getStack().getSpellsCastThisTurn().size() + "|" + board + "|" + state(p));
            }
            if (game.getStack().isEmpty()) break;
            game.getStack().resolveStack();
            finishSpyAction(game);
        }
        long elapsed = System.nanoTime() - start;
        if (mode.equals("respond") && (!names(p.getCardsIn(ZoneType.Battlefield)).equals("Aether Vial,Grizzly Bears")
                || p.getLife() != 18 || game.getStack().getSpellsCastThisTurn().size() != 1))
            throw new AssertionError("Vial did not resolve over Shock");
        return elapsed;
    }

    private void baubleSearch() {
        for (String mode : List.of("found", "empty", "stifled")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            for (Player player : game.getPlayers()) {
                player.setLife(20, null);
                fillLibrary(player, 4);
            }
            if (!mode.equals("empty")) addCardToZone("Forest", p, ZoneType.Library);
            Card bauble = addCard("Wayfarer's Bauble", p);
            addCard("Plains", p);
            addCard("Plains", p);
            addCard("Island", opp);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            game.getAction().checkStateEffects(true);
            SpellAbility search = bauble.getSpellAbilities().stream()
                    .filter(a -> a.isActivatedAbility() && a.getApi() == forge.game.ability.ApiType.ChangeZone)
                    .findFirst().orElseThrow();
            search.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController()).playWithRollback(search, null)) throw new AssertionError("Bauble activation");
            if (mode.equals("stifled")) {
                SpellAbility target = game.getStack().peekAbility();
                if (!cast(addCardToZone("Stifle", opp, ZoneType.Hand), opp, sa -> sa.getTargets().add(target))) throw new AssertionError("counter Bauble");
            }
            for (int step = 0; ; step++) {
                System.out.println("TRACE bauble-" + mode + "-" + step + "|" + game.getStack().size()
                    + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + state(p));
                if (game.getStack().isEmpty()) break;
                game.getStack().resolveStack();
                finishSpyAction(game);
            }
        }
    }

    private void upkeepWin() {
        for (String mode : List.of("win", "counter", "life")) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            p.setLife(1, null);
            opp.setLife(20, null);
            fillLibrary(p, 4);
            fillLibrary(opp, 4);
            addCard("Near-Death Experience", p);
            addCard("Mountain", p);
            addCard("Plains", p);
            addCard("Island", opp);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, p);
            game.getAction().checkStateEffects(true);
            game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase, forge.game.ability.AbilityKey.mapFromPlayer(p), false);
            finishSpyAction(game);
            SpellAbility trigger = game.getStack().peekAbility();
            if (mode.equals("counter")) {
                if (!cast(addCardToZone("Stifle", opp, ZoneType.Hand), opp, sa -> sa.getTargets().add(trigger))) throw new AssertionError("Stifle upkeep win");
            } else if (mode.equals("life")) {
                if (!cast(addCardToZone("Lightning Helix", p, ZoneType.Hand), p, sa -> sa.getTargets().add(opp))) throw new AssertionError("Helix during upkeep");
            }
            for (int step = 0; ; step++) {
                System.out.println("TRACE upkeep-win-" + mode + "-" + step + "|" + game.getStack().size() + "|" + p.getLife() + "|" + p.hasWon());
                if (game.getStack().isEmpty() || game.isGameOver()) break;
                game.getStack().resolveStack();
                finishSpyAction(game);
            }
        }
    }

    private void replicateCounters() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) {
            player.setLife(20, null);
            fillLibrary(player, 4);
        }
        for (int i = 0; i < 5; i++) addCard("Island", p);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        for (String name : List.of("Sol Ring", "Mind Stone", "Wayfarer's Bauble")) {
            Card card = addCardToZone(name, opp, ZoneType.Hand);
            SpellAbility sa = card.getFirstSpellAbility();
            sa.setActivatingPlayer(opp);
            sa.setHostCard(game.getAction().moveToStack(card, sa));
            game.getStack().add(sa);
        }
        SpellAbility target = game.getStack().peekAbility();
        Card consign = addCardToZone("Consign to Memory", p, ZoneType.Hand);
        SpellAbility sa = consign.getFirstSpellAbility();
        sa.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, cast -> cast.getTargets().add(target))) {
            throw new AssertionError("replicated Consign to Memory");
        }
        finishSpyAction(game);
        for (int step = 0; ; step++) {
            System.out.println("TRACE replicate-" + step + "|" + game.getStack().size() + "|" + state(p)
                + "|" + names(opp.getCardsIn(ZoneType.Battlefield)) + "|" + names(opp.getCardsIn(ZoneType.Graveyard)));
            if (game.getStack().isEmpty()) break;
            game.getStack().resolveStack();
            finishSpyAction(game);
        }
    }

    private void abilityCounters() {
        for (boolean fizzle : List.of(false, true)) {
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
            for (Player player : game.getPlayers()) {
                player.setLife(20, null);
                fillLibrary(player, 4);
            }
            for (int i = 0; i < 3; i++) addCard("Island", p);
            Card squelch = addCardToZone("Squelch", p, ZoneType.Hand);
            Card stifle = fizzle ? addCardToZone("Stifle", p, ZoneType.Hand) : null;
            Card pinger = addCard("Prodigal Pyromancer", opp);
            pinger.setSickness(false);
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            game.getAction().checkStateEffects(true);
            SpellAbility ping = pinger.getSpellAbilities().stream()
                    .filter(a -> a.getApi() == forge.game.ability.ApiType.DealDamage).findFirst().orElseThrow();
            ping.setActivatingPlayer(opp);
            if (!((PlayerControllerAi) opp.getController()).playWithRollback(ping, sa -> sa.getTargets().add(p))) {
                throw new AssertionError("activate Prodigal Pyromancer");
            }
            SpellAbility target = game.getStack().peekAbility();
            if (!cast(squelch, p, sa -> sa.getTargets().add(target))) throw new AssertionError("Squelch");
            if (stifle != null && !cast(stifle, p, sa -> sa.getTargets().add(target))) throw new AssertionError("Stifle");
            for (int step = 0; ; step++) {
                System.out.println("TRACE squelch-" + fizzle + "-" + step + "|" + game.getStack().size()
                    + "|" + state(p) + "|" + pinger.isTapped());
                if (game.getStack().isEmpty()) break;
                game.getStack().resolveStack();
                finishSpyAction(game);
            }
        }
    }

    private void lifeDraws() {
        for (boolean cycling : List.of(false, true)) {
            Game game=initAndCreateGame();
            Player p=game.getPlayers().get(1), opp=game.getPlayers().get(0);
            p.setLife(20,null); opp.setLife(20,null);
            for (int i=0; i<20; i++) addCardToZone("Island",p,ZoneType.Library);
            fillLibrary(opp,4);
            Card source=addCardToZone(cycling ? "Street Wraith" : "Griselbrand",p,cycling ? ZoneType.Hand : ZoneType.Battlefield);
            if (!cycling) { source.setSickness(true); source.setTapped(true); }
            game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
            game.getAction().checkStateEffects(true);
            SpellAbility ability=null;
            for (SpellAbility sa : source.getAllPossibleAbilities(p,false)) {
                if (cycling ? sa.isCycling() : sa.isActivatedAbility() && sa.getApi()==forge.game.ability.ApiType.Draw)
                    { ability=sa; break; }
            }
            if (ability==null) throw new AssertionError("missing life draw");
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError("failed to pay life");
            for (int step=0; step<=1; step++) {
                System.out.println("TRACE life-draw-" + cycling + "-" + step + "|" + state(p) + "|" +
                    p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size());
                if (step==0) { game.getStack().resolveStack(); finishSpyAction(game); }
            }
        }
    }
    private void poxwalkersFlashback() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        p.setLife(20, null); opp.setLife(20, null); fillLibrary(opp, 4);
        addCard("Poxwalkers", p);
        addCards("Narcomoeba", 2, p);
        addCardToZone("Poxwalkers", p, ZoneType.Graveyard);
        addCardToZone("Poxwalkers", opp, ZoneType.Graveyard);
        Card oracle = addCardToZone("Thassa's Oracle",p,ZoneType.Graveyard);
        Card dread = addCardToZone("Dread Return",p,ZoneType.Graveyard);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        game.getAction().checkStateEffects(true);
        SpellAbility flashback = null;
        for (SpellAbility sa : dread.getAllPossibleAbilities(p,false)) if (sa.isFlashback()) flashback = sa;
        if (flashback == null) throw new AssertionError("missing Dread Return flashback");
        flashback.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(flashback, sa -> {
            sa.resetTargets(); sa.getTargets().add(oracle);
        })) throw new AssertionError("failed to flash back Dread Return");
        finishSpyAction(game);
        for (int n = 0; n <= 4; n++) {
            System.out.println("TRACE pox-" + n + "|" + names(p.getCreaturesInPlay()) + "|" +
                p.getCreaturesInPlay().stream().filter(Card::isTapped).count() + "|" + names(p.getCardsIn(ZoneType.Graveyard)) +
                "|" + names(p.getCardsIn(ZoneType.Exile)) + "|" + names(opp.getCardsIn(ZoneType.Graveyard)) + "|" + game.getStack().size() + "|" + p.hasWon());
            if (n < 4) { game.getStack().resolveStack(); finishSpyAction(game); }
        }
    }

    private void spyWithOracleInHand(boolean islandsFirst) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        p.setLife(20, null); opp.setLife(20, null); fillLibrary(opp, 4);
        if (islandsFirst) addCards("Island", 2, p);
        addCards("Swamp", 4, p);
        if (!islandsFirst) addCards("Island", 2, p);
        for (int i = 0; i < 3; i++) addCardToZone("Undercity Informer", p, ZoneType.Library);
        for (int i = 0; i < 7; i++) addCardToZone("Lightning Bolt", p, ZoneType.Library);
        Card spy = addCardToZone("Balustrade Spy", p, ZoneType.Hand);
        Card oracle = addCardToZone("Thassa's Oracle", p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        game.getAction().checkStateEffects(true);
        if (!((PlayerControllerAi)p.getController()).getAi().deckPlan(p).combos.has(forge.ai.simulation.ComboPlan.Kind.LIBRARY_OUT)
                || !cast(spy, p, null)) throw new AssertionError("Spy was not cast");
        while (!game.getStack().isEmpty()) { game.getStack().resolveStack(); finishSpyAction(game); }
        long blue = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Island") && !c.isTapped()).count();
        boolean played = cast(oracle, p, null);
        while (!game.getStack().isEmpty()) { game.getStack().resolveStack(); finishSpyAction(game); }
        System.out.println("TRACE spy-hand-" + islandsFirst + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + blue + "|" + played + "|" + p.hasWon());
    }

    private long runSpySequence(boolean verbose, boolean guides) {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), opp=game.getPlayers().get(0);
        p.setLife(20,null); opp.setLife(20,null); fillLibrary(opp,4);
        String prefix = guides ? "guide-" : "";
        if (guides) {
            addCard("Lotus Petal",p);
            for (String name : List.of("Simian Spirit Guide","Elvish Spirit Guide","Simian Spirit Guide"))
                addCardToZone(name,p,ZoneType.Hand);
        } else addCards("Swamp",4,p);
        for (String name : List.of("Lightning Bolt","Lightning Bolt","Lightning Bolt","Balustrade Spy","Balustrade Spy","Undercity Informer","Narcomoeba","Narcomoeba",
                "Dread Return","Bridge from Below","Thassa's Oracle")) addCardToZone(name,p,ZoneType.Library);
        Card spy=addCardToZone("Balustrade Spy",p,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        game.getAction().checkStateEffects(true);
        var plan=((PlayerControllerAi)p.getController()).getAi().deckPlan(p).combos;
        if (!plan.has(forge.ai.simulation.ComboPlan.Kind.LIBRARY_OUT)) throw new AssertionError("Spy deck not recognised: "+plan.summary());
        long start=System.nanoTime();
        if (!cast(spy,p,null)) throw new AssertionError("Spy was not cast");
        if (verbose) spyState(prefix + "cast",game,p);
        for (String step : List.of("entry","reveal","first-return","second-return")) {
            if (game.getStack().isEmpty()) throw new AssertionError("no action for " + step);
            game.getStack().resolveStack(); finishSpyAction(game);
            if (verbose) spyState(prefix + step,game,p);
            if (step.equals("entry") && !game.getStack().peekAbility().getTargets().contains(p))
                throw new AssertionError("Spy aimed away from its controller: "+plan.summary()+"; safe="+plan.libraryOutSelfMillSafe(p));
        }
        Card dread=p.getCardsIn(ZoneType.Graveyard).stream().filter(c->c.getName().equals("Dread Return")).findFirst().orElseThrow();
        List<SpellAbility> candidates=new ArrayList<>();
        for (SpellAbility sa : dread.getAllPossibleAbilities(p,false)) candidates.add(sa);
        SpellAbility win=forge.ai.simulation.DreadReturnWin.sureCast(p,candidates);
        if (win==null || !((PlayerControllerAi)p.getController()).playWithRollback(win,null)) throw new AssertionError("no Dread Return play");
        finishSpyAction(game);
        if (verbose) spyState(prefix + "paid",game,p);
        for (String step : List.of("first-token","second-token","third-token","oracle","win")) {
            if (game.getStack().isEmpty()) throw new AssertionError("no action for " + step);
            game.getStack().resolveStack(); finishSpyAction(game);
            if (verbose) spyState(prefix + step,game,p);
        }
        long elapsed=System.nanoTime()-start;
        if (!p.hasWon() || p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.isToken() && c.isCreature()).count()!=3
                || !names(p.getCardsIn(ZoneType.Exile)).equals(guides ? "Dread Return,Elvish Spirit Guide,Simian Spirit Guide,Simian Spirit Guide" : "Dread Return") || !game.getStack().isEmpty())
            throw new AssertionError("incorrect Spy win");
        return elapsed;
    }

    private long runOracleSequence(int remaining, boolean verbose) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opp = game.getPlayers().get(0);
        p.setLife(20, null); opp.setLife(20, null);
        fillLibrary(opp, 4); fillLibrary(p, remaining);
        for (int i = 0; i < 3; i++) addCardToZone("Narcomoeba", p, ZoneType.Battlefield);
        addCards("Swamp", 4, p);
        Card winner = addCardToZone("Thassa's Oracle", p, ZoneType.Graveyard);
        Card dread = addCardToZone("Dread Return", p, ZoneType.Graveyard);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        game.getAction().checkStateEffects(true);
        SpellAbility flashback = null;
        for (SpellAbility sa : dread.getAllPossibleAbilities(p, false)) if (sa.isFlashback()) flashback = sa;
        if (flashback == null) throw new AssertionError("missing Dread Return graveyard ability");
        flashback.setActivatingPlayer(p);
        long start = System.nanoTime();
        if (!((PlayerControllerAi)p.getController()).playWithRollback(flashback, sa -> {
            sa.resetTargets(); sa.getTargets().add(winner);
        })) throw new AssertionError("failed to sacrifice Dread Return cost");
        for (int step = 0; step < 3; step++) {
            if (verbose) System.out.println("TRACE oracle-return-" + remaining + "-" + step + "|" + names(p.getCardsIn(ZoneType.Battlefield))
                + "|" + names(p.getCardsIn(ZoneType.Graveyard)) + "|" + names(p.getCardsIn(ZoneType.Exile))
                + "|" + p.getCardsIn(ZoneType.Library).size() + "|" + game.getStack().size() + "|" + p.hasWon());
            if (step<2) {
                game.getStack().resolveStack();
                game.getAction().checkStateEffects(true);
                if (!game.isGameOver()) game.getStack().addAllTriggeredAbilitiesToStack();
            }
        }
        long elapsed = System.nanoTime() - start;
        if (p.getCardsIn(ZoneType.Battlefield).size() != 5 ||
                p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Thassa's Oracle")).count() != 1 ||
                !names(p.getCardsIn(ZoneType.Graveyard)).equals("Narcomoeba,Narcomoeba,Narcomoeba") ||
                !names(p.getCardsIn(ZoneType.Exile)).equals("Dread Return") ||
                !game.getStack().isEmpty() || p.getCardsIn(ZoneType.Library).size() != remaining ||
                p.hasWon() != (remaining <= 2)) throw new AssertionError("incorrect Oracle end state");
        return elapsed;
    }
    private void showOmniscience() {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1),q=game.getPlayers().get(0);
        for(Player side:List.of(p,q)) {side.setLife(20,null); fillLibrary(side, 6);}
        addCards("Island",3,p);
        Card draw=addCardToZone("Serra Angel",p,ZoneType.Library); game.getAction().moveToLibrary(draw,0,null);
        Card spell=addCardToZone("Show and Tell",p,ZoneType.Hand);
        addCardToZone("Omniscience",p,ZoneType.Hand);
        addCardToZone("Lone Missionary",q,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p); finishSpyAction(game);
        if(!cast(spell,p,null)) throw new AssertionError("Show and Tell");
        for(int step=0;step<5;step++) {
            if(step==3) {
                Card angel=p.drawCards(1).getFirst(); finishSpyAction(game);
                SpellAbility free=null;
                for (SpellAbility choice:angel.getAllPossibleAbilities(p,false)) if(choice.getMayPlay()!=null && choice.getMayPlay().getHostCard().getName().equals("Omniscience")) free=choice;
                if(free==null) throw new AssertionError("missing Omniscience alternative");
                free.setActivatingPlayer(p);
                if(!((PlayerControllerAi)p.getController()).playWithRollback(free,null)) throw new AssertionError("Omniscience cast");
            } else if(step>0) {game.getStack().resolveStack(); finishSpyAction(game);}
            System.out.println("TRACE show-omni-"+step+"|"+state(p)+"|"+state(q)+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+names(q.getCardsIn(ZoneType.Battlefield))+"|"+game.getStack().size());
        }
    }
    private void entombExhume() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setLife(20, null); q.setLife(20, null);
        addCards("Swamp", 3, p);
        addCardToZone("Serra Angel",p,ZoneType.Library);
        addCardToZone("Lone Missionary",q,ZoneType.Graveyard);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p); finishSpyAction(game);
        Card entomb=addCardToZone("Entomb",p,ZoneType.Hand);
        Card exhume=addCardToZone("Exhume",p,ZoneType.Hand);
        for (int i=0;i<5;i++) {
            if (i==0 && !cast(entomb,p,null) || i==2 && !cast(exhume,p,null)) throw new AssertionError("graveyard search cast");
            if (i==1 || i==3 || i==4) {game.getStack().resolveStack(); finishSpyAction(game);}
            System.out.println("TRACE entomb-exhume-"+i+"|"+state(p)+"|"+state(q)+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"
                +names(q.getCardsIn(ZoneType.Battlefield))+"|"+p.getCardsIn(ZoneType.Library).size()+"|"+game.getStack().size());
        }
    }
    private void libraryTutor(boolean pile) {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        for (Player side: game.getPlayers()) side.setLife(20,null);
        for (int i=0; i<(pile?3:1); i++) addCardToZone("Grizzly Bears", p, ZoneType.Library);
        addCards(pile?"Island":"Swamp", pile?3:2, p);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p); finishSpyAction(game);
        Card card=addCardToZone(pile?"Intuition":"Demonic Tutor",p,ZoneType.Hand);
        if (!cast(card,p,sa->{if (pile) sa.getSubAbility().getTargets().add(q);})) throw new AssertionError("tutor cast");
        for (int i=0;i<2;i++) {
            System.out.println("TRACE library-tutor-"+pile+"-"+i+"|"+state(p)+"|"+names(p.getCardsIn(ZoneType.Library))+"|"+game.getStack().size());
            if (i==0) {game.getStack().resolveStack();finishSpyAction(game);}
        }
    }
    private void parallax() {
        Game game=initAndCreateGame(); Player p=game.getPlayers().get(1),q=game.getPlayers().get(0);
        for (Player side:game.getPlayers()) {side.setLife(20,null);fillLibrary(side,4);}
        addCards("Plains",4,p); Card bear=addCard("Grizzly Bears",q), angel=addCard("Serra Angel",q);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);finishSpyAction(game);
        Card handWave=addCardToZone("Parallax Wave",p,ZoneType.Hand);
        if(!cast(handWave,p,null))throw new AssertionError("Parallax Wave cast");
        Card wave=null;
        for(int i=0;i<8;i++) {
            if(i==1 || i==3 || i==6 || i==7) {game.getStack().resolveStack();finishSpyAction(game);}
            if(i==1) wave=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals("Parallax Wave")).findFirst().orElseThrow();
            if(i==2 || i==4) {
                SpellAbility a=wave.getSpellAbilities().stream().filter(sa->sa.isActivatedAbility() && sa.getApi()==forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
                a.setActivatingPlayer(p);Card target=i==2?bear:angel;
                if(!((PlayerControllerAi)p.getController()).playWithRollback(a,sa->sa.getTargets().add(target)))throw new AssertionError("fade cost");
            }
            if(i==5) {
                SpellAbility destroy=forge.game.ability.AbilityFactory.getAbility("DB$ Destroy | Defined$ Self",wave);
                destroy.setActivatingPlayer(p);forge.game.ability.AbilityUtils.resolve(destroy);finishSpyAction(game);
            }
            System.out.println("TRACE parallax-"+i+"|"+state(p)+"|"+names(q.getCardsIn(ZoneType.Battlefield))+"|"+names(q.getCardsIn(ZoneType.Exile))+"|"+
                (wave!=null && wave.isInPlay()?wave.getCounters(forge.game.card.CounterEnumType.FADE):-1)+"|"+game.getStack().size());
        }
    }
    private void forestLayers(boolean moonFirst, boolean includeMoon) {
        Game game=initAndCreateGame(); Player p=game.getPlayers().get(1);
        Card basic=addCard("Forest",p), dual=addCard("Savannah",p);
        if (moonFirst && includeMoon) addCard("Blood Moon",p);
        addCard("Life and Limb",p);
        if (!moonFirst && includeMoon) addCard("Blood Moon",p);
        game.getAction().checkStateEffects(true);
        for (Card c:List.of(game.getCardState(basic),game.getCardState(dual))) {
            System.out.println("TRACE land-layer-"+moonFirst+"-"+includeMoon+"-"+c.getName()+"|"+c.isCreature()+"|"+c.getType().hasSubtype("Forest")+"|"
                +c.getType().hasSubtype("Mountain")+"|"+c.getType().hasSubtype("Saproling")+"|"+c.getColor().hasGreen()+"|"+(c.isCreature()?c.getNetPower():0));
        }
    }
    private void simultaneousEntry(String first, String second, boolean existing) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        Card host = addCard("Forest", p);
        if (existing) addCard(first, p); else addCardToZone(first, p, ZoneType.Graveyard);
        Card other = addCardToZone(second, p, ZoneType.Graveyard);
        game.getAction().checkStateEffects(true);
        SpellAbility sa = forge.game.ability.AbilityFactory.getAbility("DB$ ChangeZoneAll | ChangeType$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Battlefield", host);
        sa.setActivatingPlayer(p);
        forge.game.ability.AbilityUtils.resolve(sa);
        other = game.getCardState(other);
        System.out.println("TRACE simultaneous-" + first + "-" + existing + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|"
            + other.isTapped() + "|" + other.getCounters(forge.game.card.CounterEnumType.ICE));
    }
    private void exilePlay(boolean suspended) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        for (Player side : List.of(p, q)) { side.setLife(20, null); fillLibrary(side, 9); }
        addCardToZone("Serra Angel", p, ZoneType.Graveyard);
        addCard("Darksteel Myr", q);
        String mode = suspended ? "suspend" : "cascade";
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        if (suspended) {
            addCards("Swamp", 4, p);
            Card end = addCardToZone("Living End", p, ZoneType.Hand);
            SpellAbility action = end.getSpellAbilities().stream().filter(sa -> sa.getDescription().startsWith("Suspend ")).findFirst().orElseThrow();
            action.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(action, null)) throw new AssertionError("suspend cost");
        } else {
            addCard("Forest",p); addCard("Island",p); addCard("Forest",p);
            Card end = addCardToZone("Living End", p, ZoneType.Library);
            game.getAction().moveToLibrary(end, 0, null);
            if (!cast(addCardToZone("Shardless Agent",p,ZoneType.Hand),p,null)) throw new AssertionError("cascade cast");
        }
        finishSpyAction(game);
        var time = forge.game.card.CounterType.getType("TIME");
        for (int step=0;step<(suspended ? 9 : 4);step++) {
            Card exiled = p.getCardsIn(ZoneType.Exile).stream().filter(c -> c.getName().equals("Living End")).findFirst().orElse(null);
            System.out.println("TRACE exile-play-" + mode + "-" + step + "|" + (exiled == null ? -1 : exiled.getCounters(time))
                + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + names(q.getCardsIn(ZoneType.Battlefield))
                + "|" + names(p.getCardsIn(ZoneType.Graveyard)) + "|" + names(q.getCardsIn(ZoneType.Graveyard)) + "|" + game.getStack().size());
            if (suspended && (step==0 || step==2 || step==4)) {
                game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.UPKEEP, p, 2 + step);
                game.getTriggerHandler().resetActiveTriggers();
                game.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase, forge.game.ability.AbilityKey.mapFromPlayer(p), false);
            } else if (step < (suspended ? 8 : 3)) {
                if (game.getStack().isEmpty()) throw new AssertionError(mode + " empty stack at " + step);
                game.getStack().resolveStack();
            }
            finishSpyAction(game);
        }
    }
    private void livingDeath() {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        for (Player side : List.of(p, q)) {
            side.setLife(20, null);
            fillLibrary(side, 3);
            addCardToZone("Impassioned Orator", side, ZoneType.Graveyard);
            addCardToZone("Grizzly Bears", side, ZoneType.Exile);
            addCardToZone("Darksteel Myr", side, ZoneType.Battlefield);
            addCardToZone("Forest", side, ZoneType.Graveyard);
        }
        addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
        addCardToZone("Serra Angel", q, ZoneType.Graveyard);
        addCards("Swamp", 5, p);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        finishSpyAction(game);
        if (!cast(addCardToZone("Living Death", p, ZoneType.Hand), p, null)) throw new AssertionError("Living Death");
        for (int step = 0; step < 4; step++) {
            System.out.println("TRACE living-death-" + step + "|" + state(p) + "|" + state(q)
                + "|" + names(p.getCardsIn(ZoneType.Battlefield)) + "|" + names(q.getCardsIn(ZoneType.Battlefield))
                + "|" + names(p.getCardsIn(ZoneType.Exile)) + "|" + names(q.getCardsIn(ZoneType.Exile)) + "|" + game.getStack().size());
            if (step < 3) { game.getStack().resolveStack(); finishSpyAction(game); }
        }
    }
    private void handDisruption(String spell, boolean self) {
        Game game=initAndCreateGame();
        Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
        for (Player side : game.getPlayers()) { side.setLife(20,null); fillLibrary(side,3); }
        addCard("Swamp",p);
        Player target=self ? p:q;
        addCardToZone("Forest",target,ZoneType.Hand);
        String eligible = spell.equals("Duress") ? "Murder" : spell.equals("Inquisition of Kozilek") ? "Grizzly Bears" : "Serra Angel";
        if (!spell.equals("Duress") && !self) addCardToZone("Island",target,ZoneType.Hand);
        addCardToZone(eligible,target,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p); finishSpyAction(game);
        if (!cast(addCardToZone(spell,p,ZoneType.Hand),p,sa -> sa.getTargets().add(target))) throw new AssertionError("cast " + spell);
        for(int step=0;step<2;step++) {
            System.out.println("TRACE disruption-"+spell+"-"+self+"-"+step+"|"+state(p)+"|"+state(q)+"|"+game.getStack().size());
            if(step==0) { game.getStack().resolveStack(); finishSpyAction(game); }
        }
    }
    private void reanimateLife(boolean steal) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        for (Player side: game.getPlayers()) { side.setLife(20,null); fillLibrary(side,3); }
        addCard("Swamp",p);
        Card target = addCardToZone("Serra Angel",steal ? q : p,ZoneType.Graveyard);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1,p);
        finishSpyAction(game);
        if (!cast(addCardToZone("Reanimate",p,ZoneType.Hand),p,sa -> sa.getTargets().add(target))) throw new AssertionError("Reanimate");
        for (int step=0;step<3;step++) {
            System.out.println("TRACE reanimate-"+steal+"-"+step+"|"+state(p)+"|"+state(q)+"|"+names(p.getCardsIn(ZoneType.Battlefield))+"|"+game.getStack().size());
            if (step==0) { game.getStack().resolveStack(); finishSpyAction(game); }
            if (step==1) {
                Card angel = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Serra Angel")).findFirst().orElseThrow();
                game.getAction().moveToHand(angel,null); finishSpyAction(game);
            }
        }
    }
    private void depthsSequence(String mode) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        for (Player player : game.getPlayers()) player.setLife(20, null);
        var ice = forge.game.card.CounterType.getType("ICE");
        boolean tutor = mode.equals("crop");
        boolean stage = mode.equals("stage");
        boolean single = mode.equals("remove");
        Card depths = addCardToZone("Dark Depths", p, tutor ? ZoneType.Library : ZoneType.Battlefield);
        if (!tutor) depths.addCounterInternal(ice, 10, p, false, null, null);
        game.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
        Card host;
        if (tutor) {
            addCard("Forest", p);
            host = addCardToZone("Crop Rotation", p, ZoneType.Hand);
        } else if (single || stage) {
            for (int n = 0; n < (stage ? 2 : 3); n++) addCard("Swamp", p);
            host = stage ? addCard("Thespian's Stage", p) : depths;
        } else {
            host = addCard("Vampire Hexmage", p);
        }
        if (mode.startsWith("stifle")) addCard("Island", opponent);
        if (mode.equals("wasteland") || mode.equals("quarter")) {
            addCard(mode.equals("quarter") ? "Ghost Quarter" : "Wasteland", opponent);
            if (mode.equals("quarter")) addCardToZone("Forest", p, ZoneType.Library);
        }
        finishSpyAction(game);
        var api = tutor ? forge.game.ability.ApiType.ChangeZone : stage ? forge.game.ability.ApiType.Clone : forge.game.ability.ApiType.RemoveCounter;
        SpellAbility ability = host.getSpellAbilities().stream().filter(sa -> sa.getApi()==api).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        Consumer<SpellAbility> target = sa -> { if (sa.usesTargeting()) { sa.resetTargets(); sa.getTargets().add(depths); } };
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, target)) throw new AssertionError(mode + " activation");
        for (int step=0; step < 8; step++) {
            if ((step==0 && mode.equals("stifle-ability")) || (step==1 && mode.equals("stifle-trigger"))) {
                SpellAbility top = game.getStack().peekAbility();
                if (!cast(addCardToZone("Stifle",opponent,ZoneType.Hand), opponent, sa -> sa.getTargets().add(top))) throw new AssertionError("Stifle");
            }
            if (step==1 && (mode.equals("wasteland") || mode.equals("quarter"))) {
                Card land = opponent.getCardsIn(ZoneType.Battlefield).getFirst();
                SpellAbility destroy = land.getSpellAbilities().stream().filter(sa -> sa.getApi()==forge.game.ability.ApiType.Destroy).findFirst().orElseThrow();
                destroy.setActivatingPlayer(opponent);
                if (!((PlayerControllerAi)opponent.getController()).playWithRollback(destroy, sa -> sa.getTargets().add(depths))) throw new AssertionError("land destruction");
            }
            int counters = 0;
            for (Card c : p.getCardsIn(ZoneType.Battlefield)) counters += c.getCounters(ice);
            System.out.println("TRACE depths-" + mode + "-" + step + "|" + game.getStack().size() + "|" + counters + "|" +
                    names(p.getCardsIn(ZoneType.Battlefield)) + "|" + state(p));
            if (game.getStack().isEmpty()) return;
            game.getStack().resolveStack();
            finishSpyAction(game);
        }
        throw new AssertionError("state trigger did not settle");
    }
    public static void main(String[] args) {
        try {
            CastingTrace runner = new CastingTrace();
            if (args.length >= 2 && args[0].equals("--creature-choice-bench")) {
                runner.initializeModel();
                var hands = java.nio.file.Path.of(args[1]).resolveSibling("creature-spell-hands.tsv");
                for (int round = 0; round < 8; round++) {
                    long elapsed = CreatureTutorTrace.mixedHands(runner, hands);
                    if (round > 0) System.out.printf("BENCH %d%n", elapsed);
                }
            } else if (args.length >= 1 && args[0].equals("--land-plan-bench")) {
                runner.initializeModel();
                new forge.ai.simulation.LandPlanTrace().benchmark();
            } else if (args.length >= 1 && args[0].equals("--goyf-bench")) {
                runner.initializeModel();
                GraveyardStatsTrace.benchmark(runner);
                System.exit(0);
            } else if (args.length >= 1 && args[0].equals("--spark-double-bench")) {
                runner.initializeModel();
                SparkDoubleTrace.benchmark(runner);
                System.exit(0);
            } else if (args.length >= 1 && args[0].equals("--color-layer-trace")) {
                runner.initializeModel();
                CreatureLayersTrace.runColors(runner);
            } else if (args.length >= 1 && args[0].equals("--restricted-mana-trace")) {
                runner.initializeModel();
                DimirTrace.restrictedMana(runner);
            } else if (args.length >= 1 && args[0].equals("--undo-bench")) {
                runner.initializeModel();
                UndoTrace.benchmark(runner);
            } else if (args.length >= 1 && (List.of("--token-bench","--altar-bench","--filter-bench","--dredge-bench","--oracle-bench","--spy-bench","--stiflenought-bench","--vial-bench","--selection-bench","--target-choices-bench","--morph-bench","--station-bench","--redirection-bench","--flanking-bench","--ninjutsu-bench","--graveyard-bench","--heist-bench","--beam-bench","--loyalty-bench","--blink-bench","--creature-layers-bench","--heliod-bench","--donate-bench","--persist-bench","--karn-restart-bench","--atog-bench","--tide-bench").contains(args[0]))) {
                runner.benchmark(args[0]);
            } else {
                runner.runTrace();
                runner.runTokenSequence(true);
                runner.runColorPayments();
                runner.runTwoOrColorPayments();
                runner.runImprovisePayment();
                runner.runSacrificeSequence(false, true);
                runner.runSacrificeSequence(true, true);
                runner.runPersistPayment();
                runner.runFilterPayments(true);
                runner.runTargetSearch();
                runner.runWrath();
                runner.runStorm(false);
                runner.runStorm(true);
                runner.runGraveyardTurn();
                runner.runBeseech(false); runner.runBeseech(true);
                runner.runParadox();
                runner.runVault();
                runner.runRing();
                runner.runTinker();
                runner.runSlowtrip();
                runner.runWelder();
                runner.runOath();
                runner.runRaker();
                runner.runCauldron();
                runner.runMonarch();
                runner.runSpellTaxes();
                runner.runCardCollection();
                runner.runPhasing();
                runner.runPhasingSafety();
                runner.runWheelSafety();
                runner.runMadness();
                runner.runDividedDamage();
                runner.runSimulationPicker();
                runner.runUrzaLands();
                runner.runBounceLands();
                runner.runMaze();
                runner.runReturnSpell();
                runner.runModalPlans();
                runner.runFightPlans();
                runner.runLibraryMana();
                runner.runLifeDependentPower();
                runner.runBloodghast();
                runner.runPackRat();
                runner.runAnimationLayers();
                runner.runTimedAbilities();
                runner.runMorph();
                runner.runMorphLibrary();
                runner.runDraftRankings();
                runner.runPlayerAbilities();
                runner.runGraveyardAbilities();
                runner.runChannelLands();
                runner.runForeignGraveyards();
                runner.runBetrayal();
                runner.runBetrayalPayments();
                runner.runForeignMorph();
                runner.runAlternateMana();
                runner.runTimeUpkeep();
                runner.runWightLandSearch();
                runner.runRampantGrowth();
                runner.runManifest();
                runner.runRealityShift();
                runner.runHallOfTriumph();
                AuraTrace.run(runner);
                ReanimationAuraTrace.run(runner);
                LibraryCutTrace.run(runner);
                TemurCopyTrace.run(runner);
                AirbendTrace.run(runner);
                CardValidityTrace.run(runner, java.nio.file.Path.of(args[1]).resolveSibling("card-validity.tsv"));
                DestructionSpellTrace.run(runner, java.nio.file.Path.of(args[1]).resolveSibling("destruction-spells.tsv"));
                CreatureLayersTrace.run(runner);
                RuleCounterTrace.run(runner);
                CombatExitTrace.run(runner);
                GraveyardCostTrace.run(runner);
                WarpCastTrace.run(runner);
                GroupDrawTrace.run(runner);
                OmenTrace.run(runner);
                AdventureTrace.run(runner);
                KarnRestartTrace.run(runner);
                TronSearchTrace.run(runner);
                MutateTrace.run(runner);
                MeldTrace.run(runner);
                HanweirTrace.run(runner);
                UrzaTrace.run(runner);
                TitaniaTrace.run(runner);
                CacheGrabTrace.run(runner);
                DimirTrace.run(runner);
                KalitasTrace.run(runner);
                SoulfireTrace.run(runner);
                SplitDamageTrace.run(runner);
                OutlastTrace.run(runner);
                FlankingTrace.run(runner);
                RiotTrace.run(runner);
                DashTrace.run(runner);
                PilfererTrace.run(runner);
                BlitzTrace.run(runner);
                ZoneTriggerTrace.run(runner);
                RoomTrace.run(runner);
                StickerTrace.run(runner);
                KaldraTrace.run(runner);
                FaceTrace.run(runner);
                GuardedTrace.run(runner);
                UndoTrace.run(runner);
                ControlTrace.run(runner);
                AmassTrace.run(runner);
                CounterEventTrace.run(runner, java.nio.file.Path.of(args[4]).resolveSibling("counter-events.tsv"));
                GraveyardExilerTrace.run(runner);
                OozeTrace.run(runner);
                WalkerChoiceTrace.run(runner);
                LoyaltyTrace.run(runner);
                LoyaltyTrace.combat(runner);
                LoyaltyTrace.tribal(runner);
                WhiteWalkerTrace.run(runner);
                BurnTrace.run(runner);
                EvokeTrace.run(runner);
                TempoTrace.run(runner);
                ActivationTrace.run(runner);
                DarettiTrace.run(runner);
                SleeperTrace.run(runner);
                FidelityTrace.run(runner);
                GraveyardStatsTrace.run(runner);
                AbbotTrace.run(runner);
                WarpTrace.run(runner);
                runner.runCombatTokens();
                runner.runShockLands();
                runner.runBasicLandLayers();
                runner.runBatchEntries();
                runner.runAuraTaps();
                runner.runGraveyardKeywords();
                runner.runHeist();
                runner.runDevotionDrain();
                runner.runWillReplay();
                runner.runCastingEntryChoices();
                runner.runCastRestrictions();
                runner.runModalCosts();
                runner.runRepopulate();
                runner.runHellrider();
                runner.runNinjutsu();
                runner.runBloodrush();
                runner.runDragonCombat();
                runner.runMorphCombat();
                runner.runBombardment();
                runner.runPumpAfterBlocks();
                runner.runTargetClauses();
                runner.runReinforceAndScavenge();
                runner.runForecast();
                runner.runCopySpell();
                runner.runChainLightning();
                runner.runHandSearch();
                runner.runDeferral();
                runner.runMonstrosity();
                runner.runEquipmentKeywords();
                runner.runCombatRisk();
                runner.runCreatureScores();
                runner.runDeckRepair();
                runner.runCounterReplacements();
                runner.runCounterMatrix();
                runner.runReanimation();
                runner.runProliferate();
                runner.runCounterDamage();
                runner.runDredge();
                runner.runMillReturn();
                runner.runDredgeScore();
                runner.runDiamondLine();
                runner.runTrollEntry();
                runner.runManaFlashback();
                runner.runSavingPlays();
                runner.runNamedDiscard();
                runner.runDiscardCosts();
                for (int remaining=0; remaining<=3; remaining++) runner.runOracleSequence(remaining, true);
                runner.runSpySequence(true, false);
                runner.runSpySequence(true, true);
                runner.spyWithOracleInHand(true);
                runner.spyWithOracleInHand(false);
                runner.poxwalkersFlashback();
                runner.lifeDraws();
                runner.doomsdayTurn();
                runner.pacts();
                runner.voidMirror();
                runner.abilityCounters();
                for (String answer : List.of("none", "Stifle", "Consign to Memory")) runner.stiflenoughtSequence(answer, true);
                runner.replicateCounters();
                runner.baubleSearch();
                runner.upkeepWin();
                for (String mode : List.of("respond", "wrong-value", "stifled", "raised-bounced","mystic","sister")) runner.vialSequence(mode, true);
                runner.bindingSequence(false);
                runner.bindingSequence(true);
                runner.sneakSequence();
                runner.showOmniscience();
                runner.entombExhume();
                runner.parallax();
                runner.forestLayers(false,false); runner.forestLayers(false,true); runner.forestLayers(true,true);
                runner.libraryTutor(false); runner.libraryTutor(true);
                for (boolean existing : List.of(false, true)) {
                    runner.simultaneousEntry("Island", "Glacial Fortress", existing);
                    runner.simultaneousEntry("Solemnity", "Dark Depths", existing);
                    runner.simultaneousEntry("Blood Moon", "Dark Depths", existing);
                    runner.simultaneousEntry("Life and Limb", "Clone", existing);
                }
                runner.exilePlay(false); runner.exilePlay(true);
                runner.livingDeath();
                runner.reanimateLife(false); runner.reanimateLife(true);
                for(String spell : List.of("Thoughtseize","Inquisition of Kozilek","Duress","Ostracize","Despise","Divest")) runner.handDisruption(spell,false);
                runner.handDisruption("Thoughtseize",true);
                for (String mode : List.of("remove","stage","wipe","stifle-ability","stifle-trigger","crop","wasteland","quarter")) runner.depthsSequence(mode);
                new forge.ai.simulation.LandPlanTrace().run();
                var scores = new forge.ai.simulation.HoldTrace();
                scores.run(java.nio.file.Path.of(args[1]), false);
                scores.run(java.nio.file.Path.of(args[2]), true);
                scores.selectionPolicy(java.nio.file.Path.of(args[3]));
                scores.deckPlans(java.nio.file.Path.of(args[4]));
                scores.strategyDecks(java.nio.file.Path.of(args[4]).resolveSibling("strategy-decks.tsv"));
                scores.sideboard(java.nio.file.Path.of(args[4]).resolveSibling("sideboard.tsv"));
                scores.affinityCasts(java.nio.file.Path.of(args[4]).resolveSibling("affinity-casts.tsv"));
                scores.finishingDraws(java.nio.file.Path.of(args[4]).resolveSibling("finishing-draw.tsv"));
                scores.comboAssembly(java.nio.file.Path.of(args[4]).resolveSibling("combo-assembly.tsv"));
                scores.ballista();
                scores.damageLifeFloor(java.nio.file.Path.of(args[4]).resolveSibling("damage-life-floor.tsv"));
                RecoveryTrace.run(runner, java.nio.file.Path.of(args[4]).resolveSibling("graveyard-recovery.tsv"));
                DredgeDeckTrace.run(runner);
                EvasionTrace.run(runner, java.nio.file.Path.of(args[4]).resolveSibling("combat-evasion.tsv"));
                UndyingTrace.run(runner, java.nio.file.Path.of(args[4]).resolveSibling("undying-damage.tsv"));
                SaheeliTrace.run(runner);
                BlinkTrace.run(runner);
                LilianaTrace.run(runner);
                ProtectionTrace.run(runner);
                HeliodTrace.run(runner);
                TenderTrace.run(runner);
                UntapLandsTrace.run(runner);
                HighTideTrace.run(runner);
                CountedManaTrace.run(runner);
                ManaRefundTrace.run(runner);
                GroveTrace.run(runner);
                BlackSunTrace.run(runner);
                PreparedTrace.run(runner);
                GraveyardSpellCopyTrace.run(runner);
                WardTrace.run(runner);
                BeholdBlightTrace.run(runner);
                ChampionEntryTrace.run(runner);
                PerpetualTrace.run(runner);
                PowerUpTrace.run(runner);
                DeathCopyTrace.run(runner);
                SparkDoubleTrace.run(runner);
                NeedleTrace.run(runner);
                RevealLandTrace.run(runner,java.nio.file.Path.of(args[1]).resolveSibling("reveal-lands.tsv"));
                PathwayTrace.run(runner,java.nio.file.Path.of(args[1]).resolveSibling("pathways.txt"));
                SpellLandTrace.run(runner,java.nio.file.Path.of(args[1]).resolveSibling("spell-lands.txt"));
                CreatureTutorTrace.run(runner);
                CreatureTutorTrace.destruction(runner);
                CreatureTutorTrace.mixedHands(runner, java.nio.file.Path.of(args[1]).resolveSibling("creature-spell-hands.tsv"));
                MindOverMatterTrace.run(runner);
                PriorityChoiceTrace.run(runner);
                AlternativeCostTrace.run(runner);
                DonateTrace.run(runner);
                PersistTrace.run(runner);
                AtogTrace.run(runner);
                TargetedEntryTrace.run(runner,java.nio.file.Path.of(args[1]).resolveSibling("targeted-entry-cards.txt"));
                NajeelaTrace.run(runner);
                ReflectedManaTrace.run(runner,java.nio.file.Path.of(args[1]).resolveSibling("reflected-mana.tsv"));
                scores.openings(java.nio.file.Path.of(args[4]).resolveSibling("combo-openings.tsv"));
                for (String spell : List.of("Opt","Preordain","Consider","Impulse","Strategic Planning","Brainstorm","Augury Owl","Watcher in the Mist")) {
                    runner.selectionSequence(spell, true);
                }
            }
            System.exit(0);
        } catch (Throwable e) {
            e.printStackTrace();
            System.exit(1);
        }
    }
}
