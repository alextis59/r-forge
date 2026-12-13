package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

/** Observe the stack and all resources paid before a spell can be answered. */
final class AlternativeCostTrace {
    private static String cards(Player p, ZoneType zone) {
        return p.getCardsIn(zone).stream().map(c -> c.getName() + (c.isTapped() && zone == ZoneType.Battlefield ? "*" : ""))
            .sorted().collect(Collectors.joining(","));
    }

    private static void state(String mode, String step, Game g, Player p, Player q) {
        System.out.printf("TRACE alt-%s-%s|%d|%d,%d|%s|%s|%s|%s|%s|%s|%s%n", mode,step,g.getStack().size(),
            p.getLife(),q.getLife(),cards(p,ZoneType.Hand),cards(p,ZoneType.Battlefield),cards(p,ZoneType.Exile),
            cards(p,ZoneType.Graveyard),cards(q,ZoneType.Battlefield),cards(q,ZoneType.Graveyard),cards(q,ZoneType.Exile));
    }

    private static void conditions(CastingTrace t) {
        for (int board = 0; board < 5; board++) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1); p.setLife(20,null); q.setLife(20,null);
            if (board == 1) p.addCommander(t.addCardToZone("Isamaru, Hound of Konda",p,ZoneType.Command));
            if (board == 2) {
                t.addCard("Underground Sea",p); t.addCard("Forest",q);
                p.addCommander(t.addCard("Isamaru, Hound of Konda",p));
            }
            if (board == 3) {
                t.addCard("Island",p); t.addCard("Mountain",q);
                q.addCommander(t.addCard("Isamaru, Hound of Konda",q));
            }
            if (board == 4) t.addCard("Swamp",p);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, board % 2 == 0 ? p : q);
            t.finishSpyAction(g);
            for (String name : List.of("Force of Negation", "Snuff Out", "Fierce Guardianship", "Submerge")) {
                Card c = t.addCardToZone(name,p,ZoneType.Hand);
                var sa = c.getFirstSpellAbility();
                sa.setActivatingPlayer(p);
                boolean offered = !forge.game.staticability.StaticAbilityAlternativeCost.alternativeCosts(sa,c,p).isEmpty();
                System.out.printf("TRACE alt-condition-%d-%s|%b%n",board,name,offered);
            }
        }
    }

    static void run(CastingTrace t) {
        conditions(t);
        for (String mode : List.of("lethal","harmless","short-mana")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1); p.setLife(mode.equals("harmless") ? 20 : 3,null); q.setLife(20,null);
            g.AI_FLAT_MONTE_CARLO = true; g.AI_FLAT_MONTE_CARLO_MAX = true;
            t.addCards("Island",mode.equals("short-mana") ? 4 : 5,p);
            t.addCardToZone("Force of Will",p,ZoneType.Hand);
            t.addCard("Mountain",q);
            for (int i=0;i<10;i++) { t.addCardToZone("Island",p,ZoneType.Library); t.addCardToZone("Mountain",q,ZoneType.Library); }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,q);
            Card bolt = t.addCardToZone("Lightning Bolt",q,ZoneType.Hand);
            if (!t.cast(bolt,q,sa -> sa.getTargets().add(p))) throw new AssertionError(mode);
            t.finishSpyAction(g);
            var chosen = ((PlayerControllerAi)p.getController()).chooseSpellAbilityToPlay();
            int mana = chosen == null || chosen.isEmpty() ? -1 : chosen.get(0).getPayCosts().getTotalMana().getCMC();
            System.out.printf("TRACE alt-only-printed-%s|%d%n",mode,mana);
        }
        for (String mode : List.of("pitch-before", "pitch-after", "pitch-spells", "pitch-power", "pitch-bodies", "force-printed", "negation", "daze", "daze-pay", "daze-ordered", "fireblast", "fireblast-countered", "fireblast-tax")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1); p.setLife(20,null); q.setLife(20,null);
            boolean burn = mode.startsWith("fireblast");
            boolean daze = mode.startsWith("daze");
            boolean printed = mode.equals("force-printed");
            String name = burn ? "Fireblast" : daze ? "Daze" : mode.equals("negation") ? "Force of Negation" : "Force of Will";
            for (int i=0;i<10;i++) { t.addCardToZone("Island",p,ZoneType.Library); t.addCardToZone("Mountain",q,ZoneType.Library); }
            if (mode.equals("pitch-before")) t.addCardToZone("Brainstorm",p,ZoneType.Hand);
            Card card = t.addCardToZone(name,p,ZoneType.Hand);
            if (mode.equals("pitch-after") || mode.equals("negation") || printed) t.addCardToZone("Brainstorm",p,ZoneType.Hand);
            for (String pitch : switch (mode) {
                case "pitch-spells" -> List.of("Divination", "Brainstorm");
                case "pitch-power" -> List.of("Air Elemental", "Divination");
                case "pitch-bodies" -> List.of("Air Elemental", "Wind Drake");
                default -> List.<String>of();
            }) t.addCardToZone(pitch,p,ZoneType.Hand);
            if (burn) {
                t.addCards("Mountain",2,p);
                if (mode.equals("fireblast-tax")) t.addCard("Sphere of Resistance",q);
                if (mode.equals("fireblast-countered")) t.addCards("Island",2,q);
            } else {
                if (mode.equals("daze-ordered")) {
                    t.addCard("Volcanic Island",p);
                    t.addCard("Island",p).setTapped(true);
                } else if (daze || printed) t.addCards("Island", printed ? 5 : 1,p);
                t.addCards("Mountain",mode.equals("daze-pay") ? 2 : 1,q);
            }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, burn ? p : q);
            t.finishSpyAction(g);
            if (!burn) {
                Card bolt = t.addCardToZone("Lightning Bolt",q,ZoneType.Hand);
                if (!t.cast(bolt,q,sa -> sa.getTargets().add(p))) throw new AssertionError(mode+" threat");
                t.finishSpyAction(g);
            }
            SpellAbility threat = burn ? null : g.getStack().peekAbility();
            SpellAbility sa = card.getAllPossibleAbilities(p, true).stream()
                .filter(a -> a.isSpell() && (a.getPayCosts().getTotalMana().getCMC() > 0) == printed).findFirst().orElseThrow();
            sa.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, a -> {
                a.resetTargets();
                if (burn) a.getTargets().add(q); else a.getTargets().add(threat);
            })) throw new AssertionError(mode+" payment");
            t.finishSpyAction(g);
            state(mode,"paid",g,p,q);
            if (mode.equals("fireblast-countered")) {
                Card counter = t.addCardToZone("Counterspell",q,ZoneType.Hand);
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(counter,q,a -> a.getTargets().add(target))) throw new AssertionError(mode+" response");
                t.finishSpyAction(g);
            }
            t.finishStack(g);
            state(mode,"resolved",g,p,q);
        }
    }
}
