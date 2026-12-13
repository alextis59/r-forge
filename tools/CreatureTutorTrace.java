package forge.ai;

import forge.ai.simulation.SpellAbilityPicker;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.stream.Collectors;

final class CreatureTutorTrace {
    private static forge.game.Game position(
            CastingTrace t, String tutor, String mode, PhaseType phase, boolean ownTurn) {
        var g = t.initAndCreateGame();
        var p = g.getPlayers().get(1);
        var q = g.getPlayers().get(0);
        p.setTeam(0);
        q.setTeam(1);
        p.setLife(20, null);
        q.setLife(20, null);
        g.AI_FLAT_MONTE_CARLO = false;
        t.addCards("Forest", 3, p);
        if (!mode.equals("convoke")) {
            t.addCards("Mountain", 3, p);
            t.addCards("Plains", 3, p);
        } else {
            t.addCards("Grizzly Bears", 2, p);
        }
        List<String> lib =
                switch (mode) {
                    case "original" ->
                            List.of(
                                    "Birds of Paradise",
                                    "Grizzly Bears",
                                    "Endurance",
                                    "Apex Devastator",
                                    "Emrakul, the Aeons Torn");
                    case "colors" -> List.of("Grizzly Bears", "Hill Giant", "Serra Angel");
                    case "empty" -> List.of("Plains", "Island");
                    case "zero" -> List.of("Dryad Arbor", "Island");
                    default -> List.of("Grizzly Bears", "Apex Devastator");
                };
        for (String c : lib) t.addCardToZone(c, p, ZoneType.Library);
        t.addCardToZone("Lightning Bolt", q, ZoneType.Graveyard);
        t.addCardToZone("Mountain", q, ZoneType.Library);
        t.addCardToZone(tutor, p, ZoneType.Hand);
        g.getPhaseHandler().devModeSet(phase, ownTurn ? p : q);
        t.finishSpyAction(g);
        return g;
    }

    static void run(CastingTrace t) {
        for (String tutor : List.of("Green Sun's Zenith", "Chord of Calling", "Nature's Rhythm"))
            for (String mode : List.of("original", "colors", "empty", "zero", "convoke")) {
                for (boolean ownTurn : List.of(true, false)) {
                    for (PhaseType phase :
                            List.of(PhaseType.MAIN1, PhaseType.MAIN2, PhaseType.END_OF_TURN)) {
                        var probe = position(t, tutor, mode, phase, ownTurn);
                        var player = probe.getPlayers().get(1);
                        var plays =
                                ((PlayerControllerAi) player.getController())
                                        .chooseSpellAbilityToPlay();
                        var cast = plays == null || plays.isEmpty() ? null : plays.get(0);
                        System.out.printf(
                                "TRACE tutor-priority-%s-%s-%s-%s|%s|%d%n",
                                tutor,
                                mode,
                                ownTurn,
                                phase,
                                cast == null ? "pass" : cast.getHostCard().getName(),
                                cast == null ? -1 : cast.getXManaCostPaid());
                    }
                }
                var g = position(t, tutor, mode, PhaseType.MAIN2, true);
                var p = g.getPlayers().get(1);
                var q = g.getPlayers().get(0);
                var spell = p.getCardsIn(ZoneType.Hand).getFirst();
                var a = new SpellAbilityPicker(p).chooseSpellAbilityToPlay(null);
                int x = a == null ? -1 : a.getXManaCostPaid();
                if (a != null) {
                    if (!((PlayerControllerAi) p.getController()).playWithRollback(a, null))
                        throw new AssertionError(tutor);
                    g.getStack().resolveStack();
                    t.finishSpyAction(g);
                }
                int pending = g.getStack().size();
                t.finishStack(g);
                System.out.printf(
                        "TRACE tutor-%s-%s|%d|%s|%s|%d|%d|%d|%d%n",
                        tutor,
                        mode,
                        x,
                        p.getCreaturesInPlay().stream()
                                .map(Card::getName)
                                .sorted()
                                .collect(Collectors.joining(",")),
                        g.getCardState(spell).getZone().getZoneType(),
                        p.getCardsIn(ZoneType.Library).size(),
                        p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count(),
                        pending,
                        q.getCardsIn(ZoneType.Graveyard).size());
            }
    }

    static void destruction(CastingTrace t) {
        for (String mode : List.of("ordinary","bounce-target","bounce-source","stifle","regenerate","no-regeneration","friendly","immune")) {
            var g = t.initAndCreateGame();
            var p = g.getPlayers().get(1);
            var q = g.getPlayers().get(0);
            p.setTeam(0);
            q.setTeam(1);
            p.setLife(20, null);
            q.setLife(20, null);
            t.fillLibrary(p,4);
            t.fillLibrary(q,4);
            t.addCards("Swamp",5,p);
            t.addCard("Island",q);
            t.addCard("Forest",q);
            t.addCard("Black Knight",q);
            t.addCard("Juggernaut",q);
            t.addCard("White Knight",q);
            boolean useShield = mode.equals("regenerate") || mode.equals("no-regeneration");
            String destroyer = mode.equals("no-regeneration") ? "Nekrataal" : "Shriekmaw";
            String name = useShield ? "River Boa" : "Grizzly Bears";
            var owner = mode.equals("friendly") ? p : q;
            Card victim = mode.equals("immune") ? null : t.addCard(name,owner);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(destroyer,p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            int pending = g.getStack().size();
            String target = pending == 0 ? "-" : g.getStack().peekAbility().getTargets().getTargetCards().getFirst().getName();
            if (mode.equals("bounce-target")) g.getAction().moveToHand(victim,null);
            if (mode.equals("bounce-source")) {
                Card source = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(destroyer)).findFirst().orElseThrow();
                g.getAction().moveToHand(source,null);
            }
            if (mode.equals("stifle")) {
                var top = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(top))) throw new AssertionError(mode);
            }
            if (useShield) {
                var ability = victim.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.Regenerate).findFirst().orElseThrow();
                ability.setActivatingPlayer(q);
                if (!((PlayerControllerAi)q.getController()).playWithRollback(ability,null)) throw new AssertionError(mode);
            }
            t.finishSpyAction(g);
            t.finishStack(g);
            var survivor = owner.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(name)).findFirst();
            System.out.printf("TRACE shriekmaw-%s|%d|%s|%s|%s|%s|%s%n",mode,pending,target,
                    victim == null ? "-" : g.getCardState(victim).getZone().getZoneType(),
                    survivor.isPresent() && survivor.get().isTapped(),
                    p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c->c.getName().equals(destroyer)),
                    q.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().collect(Collectors.joining(",")));
        }
    }

    static long mixedHands(CastingTrace t, java.nio.file.Path hands) throws java.io.IOException {
        long elapsed = 0;
        int hand = 0;
        for (String line : java.nio.file.Files.readAllLines(hands)) {
            String[] cards = line.split("\t");
            for (int lands : List.of(0, 3, 5, 9)) {
                for (PhaseType phase : List.of(PhaseType.MAIN1, PhaseType.MAIN2)) {
                    var g = t.initAndCreateGame();
                    var p = g.getPlayers().get(1);
                    var q = g.getPlayers().get(0);
                    p.setTeam(0);
                    q.setTeam(1);
                    p.setLife(20, null);
                    q.setLife(20, null);
                    g.AI_FLAT_MONTE_CARLO = false;
                    if (lands > 0) t.addCards(cards[0], lands, p);
                    t.addCard("Grizzly Bears", q).setSickness(false);
                    for (String name : List.of("Birds of Paradise", "Grizzly Bears", "Endurance",
                            "Rumbling Baloth", "Apex Devastator", "Emrakul, the Aeons Torn"))
                        t.addCardToZone(name, p, ZoneType.Library);
                    for (int i = 1; i < cards.length; i++) t.addCardToZone(cards[i], p, ZoneType.Hand);
                    t.addCardToZone("Lightning Bolt", q, ZoneType.Graveyard);
                    t.addCardToZone("Mountain", q, ZoneType.Library);
                    g.getPhaseHandler().devModeSet(phase, p);
                    t.finishSpyAction(g);
                    var controller = (PlayerControllerAi) p.getController();
                    long start = System.nanoTime();
                    var plays = controller.chooseSpellAbilityToPlay();
                    var cast = plays == null || plays.isEmpty() ? null : plays.get(0);
                    int x = cast == null || cast.getXManaCostPaid() == null ? 0 : cast.getXManaCostPaid();
                    if (cast != null && !controller.playWithRollback(cast, null))
                        throw new AssertionError("Could not cast " + cast);
                    elapsed += System.nanoTime() - start;
                    System.out.printf("TRACE tutor-hand-%d-%d-%s|%s|%d|%s|%s|%d%n",
                            hand, lands, phase, cast == null ? "pass" : cast.getHostCard().getName(), x,
                            cast != null && cast.isEvoke(),
                            p.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().collect(Collectors.joining(",")),
                            p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
                }
            }
            hand++;
        }
        return elapsed;
    }
}
