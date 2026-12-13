package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.stream.Collectors;

final class ZoneTriggerTrace {
    private static String cards(Player p, ZoneType zone) {
        return p.getCardsIn(zone).stream()
                .map(Card::getName)
                .sorted()
                .collect(Collectors.joining(","));
    }

    private static void trace(String mode, String step, Game g, Player p, Player q) {
        String tokens =
                p.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(Card::isToken)
                        .map(
                                c ->
                                        c.getName()
                                                + "/"
                                                + c.isTapped()
                                                + "/"
                                                + c.hasKeyword(Keyword.VIGILANCE)
                                                + "/"
                                                + c.hasKeyword(Keyword.LIFELINK))
                        .sorted()
                        .collect(Collectors.joining(","));
        System.out.println(
                "TRACE zone-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + q.getLife()
                        + "|"
                        + g.getStack().size()
                        + "|"
                        + p.getCardsIn(ZoneType.Battlefield).size()
                        + "|"
                        + cards(p, ZoneType.Hand)
                        + "|"
                        + cards(p, ZoneType.Graveyard)
                        + "|"
                        + cards(p, ZoneType.Exile)
                        + "|"
                        + tokens);
    }

    private static void controlState(String mode, String step, Game g, Player p, Player q) {
        Card bear =
                g.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(c -> c.getName().equals("Grizzly Bears"))
                        .findFirst()
                        .orElse(null);
        String state =
                bear == null
                        ? "-"
                        : (bear.getController().equals(p) ? "A" : "B")
                                + "/"
                                + (bear.getOwner().equals(q))
                                + "/"
                                + bear.isArtifact()
                                + "/"
                                + bear.getNetPower()
                                + "/"
                                + bear.getDamage();
        long tapped = p.getLandsInPlay().stream().filter(Card::isTapped).count();
        System.out.println(
                "TRACE control-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + state
                        + "|"
                        + tapped
                        + "|"
                        + cards(p, ZoneType.Hand)
                        + "|"
                        + cards(q, ZoneType.Hand)
                        + "|"
                        + cards(q, ZoneType.Graveyard)
                        + "|"
                        + g.getStack().size());
    }

    private static void runControl(CastingTrace t) {
        for (String mode :
                List.of(
                        "take",
                        "target-bounced",
                        "source-bounced",
                        "stifle",
                        "in-response",
                        "equipment",
                        "returned")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Card mem = t.addCard("Memnarch", p);
            Card bear = t.addCard("Grizzly Bears", q);
            t.addCards("Island", 7, p);
            t.addCard("Island", q);
            t.addCard("Mountain", q);
            if (mode.equals("equipment")) t.addCard("Bonesplitter", q).attachToEntity(bear, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            for (var api :
                    List.of(
                            forge.game.ability.ApiType.Animate,
                            forge.game.ability.ApiType.GainControl)) {
                if (api == forge.game.ability.ApiType.GainControl && mode.equals("in-response")) {
                    if (!t.cast(
                            t.addCardToZone("Shock", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(bear))) throw new AssertionError(mode);
                }
                var ab =
                        mem.getSpellAbilities().stream()
                                .filter(sa -> sa.getApi() == api)
                                .findFirst()
                                .orElseThrow()
                                .copy();
                ab.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController())
                        .playWithRollback(ab, sa -> sa.getTargets().add(bear)))
                    throw new AssertionError(mode + " " + api);
                if (api == forge.game.ability.ApiType.GainControl
                        && List.of("stifle", "target-bounced", "source-bounced").contains(mode)) {
                    var top = g.getStack().peekAbility();
                    boolean paid =
                            mode.equals("stifle")
                                    ? t.cast(
                                            t.addCardToZone("Stifle", q, ZoneType.Hand),
                                            q,
                                            sa -> sa.getTargets().add(top))
                                    : t.cast(
                                            t.addCardToZone("Unsummon", q, ZoneType.Hand),
                                            q,
                                            sa ->
                                                    sa.getTargets()
                                                            .add(
                                                                    mode.equals("target-bounced")
                                                                            ? bear
                                                                            : mem));
                    if (!paid) throw new AssertionError(mode);
                    g.getStack().resolveStack();
                    t.finishSpyAction(g);
                }
                if (!g.getStack().isEmpty()) g.getStack().resolveStack();
                t.finishSpyAction(g);
                controlState(
                        mode,
                        api == forge.game.ability.ApiType.Animate ? "typed" : "control",
                        g,
                        p,
                        q);
            }
            if (mode.equals("returned")) {
                Card current =
                        p.getCreaturesInPlay().stream()
                                .filter(c -> c.getName().equals("Grizzly Bears"))
                                .findFirst()
                                .orElseThrow();
                if (!t.cast(
                        t.addCardToZone("Unsummon", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(current))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            controlState(mode, "done", g, p, q);
        }
    }

    private static void stolenState(
            String mode, String step, String name, Game g, Player p, Player q) {
        System.out.println(
                "TRACE stolen-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + p.getCreaturesInPlay().anyMatch(c -> c.getName().equals(name))
                        + "|"
                        + g.getStack().size()
                        + "|"
                        + cards(p, ZoneType.Hand)
                        + "|"
                        + cards(q, ZoneType.Hand)
                        + "|"
                        + cards(p, ZoneType.Graveyard)
                        + "|"
                        + cards(q, ZoneType.Graveyard));
    }

    private static void stolenCasts(CastingTrace t) {
        for (String mode : List.of("dash", "blitz")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            boolean dash = mode.equals("dash");
            String name = dash ? "Mardu Scout" : "Tenacious Underdog";
            Card mem = t.addCard("Memnarch", p);
            t.addCards("Island", 7, p);
            t.addCards(dash ? "Mountain" : "Swamp", 7, q);
            t.addCardToZone("Wastes", p, ZoneType.Library);
            t.addCardToZone("Plains", q, ZoneType.Library);
            Card host = t.addCardToZone(name, q, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, q);
            t.finishSpyAction(g);
            var alt =
                    host.getAllPossibleAbilities(q, true).stream()
                            .filter(sa -> dash ? sa.isDash() : sa.isBlitz())
                            .findFirst()
                            .orElseThrow()
                            .copy();
            alt.setActivatingPlayer(q);
            if (!((PlayerControllerAi) q.getController()).playWithRollback(alt, null))
                throw new AssertionError(mode);
            t.finishStack(g);
            Card obj =
                    q.getCreaturesInPlay().stream()
                            .filter(c -> c.getName().equals(name))
                            .findFirst()
                            .orElseThrow();
            for (var api :
                    List.of(
                            forge.game.ability.ApiType.Animate,
                            forge.game.ability.ApiType.GainControl)) {
                var ab =
                        mem.getSpellAbilities().stream()
                                .filter(sa -> sa.getApi() == api)
                                .findFirst()
                                .orElseThrow()
                                .copy();
                ab.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController())
                        .playWithRollback(ab, sa -> sa.getTargets().add(obj)))
                    throw new AssertionError(mode);
                t.finishStack(g);
            }
            if (!g.getPhaseHandler()
                    .devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g)))
                throw new AssertionError(mode);
            t.finishSpyAction(g);
            stolenState(mode, "end", name, g, p, q);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            stolenState(mode, "resolved", name, g, p, q);
            if (!dash) {
                Card stolen =
                        p.getCreaturesInPlay().stream()
                                .filter(c -> c.getName().equals(name))
                                .findFirst()
                                .orElseThrow();
                if (!t.cast(
                        t.addCardToZone("Murder", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(stolen))) throw new AssertionError(mode);
                g.getStack().resolveStack();
                t.finishSpyAction(g);
                stolenState(mode, "dies", name, g, p, q);
                t.finishStack(g);
                stolenState(mode, "draw", name, g, p, q);
            }
        }
    }

    private static void landDeaths(CastingTrace t) {
        for (String mode :
                List.of(
                        "armageddon",
                        "protect-teysa",
                        "protect-gitrog",
                        "wrath-both",
                        "hush-mixed",
                        "hush-arbor",
                        "stifle-land",
                        "mill-lands",
                        "discard-lands")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Card teysa = t.addCard("Teysa Karlov", p);
            Card gitrog = t.addCard("The Gitrog Monster", p);
            Card arbor = t.addCard("Dryad Arbor", p);
            if (mode.startsWith("protect-"))
                t.addCard("Indestructibility", p)
                        .attachToEntity(mode.equals("protect-teysa") ? teysa : gitrog, null);
            if (mode.startsWith("hush-")) t.addCard("Hushbringer", q);
            t.addCards("Plains", 4, p);
            t.addCard("Swamp", p);
            t.addCard("Island", p);
            t.addCard("Island", q);
            for (int i = 0; i < 8; i++) t.addCardToZone("Plains", p, ZoneType.Library);
            String spell =
                    switch (mode) {
                        case "protect-teysa", "protect-gitrog", "wrath-both" -> "Wrath of God";
                        case "hush-arbor", "stifle-land" -> "Doom Blade";
                        case "mill-lands" -> "Tome Scour";
                        case "discard-lands" -> "Mind Rot";
                        default -> "Armageddon";
                    };
            Card c = t.addCardToZone(spell, p, ZoneType.Hand);
            if (mode.equals("discard-lands")) {
                t.addCardToZone("Forest", p, ZoneType.Hand);
                t.addCardToZone("Mountain", p, ZoneType.Hand);
            }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            boolean paid =
                    switch (mode) {
                        case "hush-arbor", "stifle-land" -> t.cast(c, p, sa -> sa.getTargets().add(arbor));
                        case "mill-lands", "discard-lands" ->
                                t.cast(c, p, sa -> sa.getTargets().add(p));
                        default -> t.cast(c, p, null);
                    };
            if (!paid) throw new AssertionError(mode);
            trace(mode, "cast", g, p, q);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            trace(mode, "resolves", g, p, q);
            if (mode.equals("stifle-land")) {
                var target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            if (!g.getStack().isEmpty()) {
                g.getStack().resolveStack();
                t.finishSpyAction(g);
            }
            trace(mode, "first", g, p, q);
            t.finishStack(g);
            trace(mode, "done", g, p, q);
        }
    }

    private static void phaseSacrifices(CastingTrace t) {
        for (int spells = 0; spells <= 2; spells++) {
            for (int life : List.of(1, 2, 3, 4, 5)) {
                Game g = t.initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(1);
                q.setTeam(0);
                p.setLife(20, null);
                q.setLife(life, null);
                t.addCard("Fandaniel, Telophoroi Ascian", p);
                Card victim = t.addCard("Adelbert Steiner", q);
                for (int i = 0; i < spells; i++) {
                    t.addCardToZone(i == 0 ? "The Crystal's Chosen" : "Opt", p, ZoneType.Graveyard);
                }
                for (Player seat : List.of(p, q)) {
                    for (int i = 0; i < 10; i++) t.addCardToZone("Plains", seat, ZoneType.Library);
                }
                t.playUntilNextTurn(g);
                System.out.printf("TRACE phase-sacrifice-%d-%d|%d|%b|%b%n",
                        spells, life, q.getLife(), q.getZone(ZoneType.Graveyard).contains(victim), g.isGameOver());
            }
        }
    }

    static void run(CastingTrace t) {
        phaseSacrifices(t);
        runControl(t);
        stolenCasts(t);
        landDeaths(t);
        for (String mode :
                List.of(
                        "plain",
                        "naban",
                        "pan",
                        "both",
                        "hush",
                        "hush-pan",
                        "hush-wizard",
                        "hush-book",
                        "hush-enters",
                        "doorkeeper",
                        "norn",
                        "enemy-norn",
                        "stifle",
                        "wrath",
                        "legend",
                        "hush-wrath")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            String spell;
            if (mode.equals("legend") || mode.endsWith("wrath")) {
                t.addCard("Teysa Karlov", p);
                t.addCard("Xathrid Necromancer", p);
                if (mode.equals("hush-wrath")) t.addCard("Hushbringer", q);
                t.addCards("Plains", 3, p);
                t.addCard("Swamp", p);
                spell = mode.equals("legend") ? "Teysa Karlov" : "Wrath of God";
            } else {
                t.addCard("Ingenious Artillerist", p);
                if (List.of("naban", "both", "hush", "hush-wizard", "hush-book", "hush-enters")
                        .contains(mode)) t.addCard("Naban, Dean of Iteration", p);
                if (List.of("pan", "both", "hush-pan", "stifle").contains(mode))
                    t.addCard("Panharmonicon", p);
                if (List.of("hush", "hush-pan", "hush-wizard", "hush-book").contains(mode))
                    t.addCard("Hushbringer", q);
                if (mode.equals("doorkeeper")) t.addCard("Doorkeeper Thrull", q);
                if (mode.equals("norn") || mode.equals("enemy-norn"))
                    t.addCard("Elesh Norn, Mother of Machines", mode.equals("norn") ? p : q);
                if (!mode.equals("hush-wizard")) t.addCardToZone("Spellbook", p, ZoneType.Library);
                if (!mode.equals("hush-book")) t.addCardToZone("Memnarch", p, ZoneType.Library);
                if (mode.equals("hush-enters")) t.addCardToZone("Hushbringer", p, ZoneType.Library);
                t.addCardToZone("Lightning Bolt", p, ZoneType.Library);
                t.addCards("Island", 3, p);
                t.addCards("Forest", 2, p);
                t.addCards("Mountain", 2, p);
                t.addCard("Island", q);
                spell = "Genesis Ultimatum";
            }
            Card c = t.addCardToZone(spell, p, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            if (!t.cast(c, p, null)) throw new AssertionError(mode);
            trace(mode, "cast", g, p, q);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            trace(mode, "resolves", g, p, q);
            if (mode.equals("stifle")) {
                var target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
                g.getStack().resolveStack();
                t.finishSpyAction(g);
                trace(mode, "countered", g, p, q);
            }
            if (!g.getStack().isEmpty()) {
                g.getStack().resolveStack();
                t.finishSpyAction(g);
            }
            trace(mode, "first", g, p, q);
            t.finishStack(g);
            trace(mode, "done", g, p, q);
        }
    }
}
