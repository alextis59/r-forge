package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.staticability.StaticAbilityCantBeCast;
import forge.game.zone.ZoneType;

import java.util.List;

final class NeedleTrace {
    private record Case(String name, ZoneType zone, boolean mana) {}

    private static boolean allowed(SpellAbility sa, Card c, Player p) {
        sa.setActivatingPlayer(p);
        return !StaticAbilityCantBeCast.cantBeActivatedAbility(sa, c, p);
    }

    private static void payment(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
        p.setTeam(1);
        other.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCard("Forest", p);
        Card star = t.addCard("Chromatic Star", p);
        t.addCard("Pithing Needle", other).addNamedCard("Chromatic Star");
        Card draw = t.addCardToZone("Island", p, ZoneType.Library);
        Card bolt = t.addCardToZone("Lightning Bolt", p, ZoneType.Hand);
        if (!t.cast(
                bolt,
                p,
                sa -> {
                    sa.getTargets().add(other);
                    SpellAbility mana = star.getManaAbilities().get(0);
                    mana.setActivatingPlayer(p);
                    mana.getManaPart().setExpressChoice("R");
                    if (!ComputerUtil.playNoStack(p, mana, g, false))
                        throw new AssertionError("activate Star");
                })) throw new AssertionError("pay for Bolt");
        t.finishSpyAction(g);
        for (int step = 0; step < 3; step++) {
            System.out.printf(
                    "TRACE needle-star-payment-%d|%d|%b|%b|%d%n",
                    step,
                    g.getStack().size(),
                    g.findById(star.getId()).isInZone(ZoneType.Graveyard),
                    g.findById(draw.getId()).isInZone(ZoneType.Hand),
                    other.getLife());
            if (!g.getStack().isEmpty()) {
                g.getStack().resolveStack();
                t.finishSpyAction(g);
            }
        }
    }

    private static void spyglass(CastingTrace t) {
        for (String mode : List.of("hand", "key-hand", "mana", "nonmana", "empty")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
            p.setTeam(1);
            other.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Plains", 2, p);
            Card shown = null, hidden = null;
            if (mode.equals("hand") || mode.equals("key-hand")) {
                shown = t.addCardToZone("Llanowar Elves", other, ZoneType.Hand);
                hidden = t.addCardToZone("Elvish Mystic", other, ZoneType.Library);
                if (mode.equals("key-hand")) {
                    other.getRegisteredPlayer().getDeck().addKeyCard("Elvish Mystic");
                    other.getRegisteredPlayer().getDeck().addKeyCard("Llanowar Elves");
                }
            } else if (mode.equals("mana")) {
                t.addCard("Island", other);
                shown = t.addCardToZone("Flying Men", other, ZoneType.Hand);
            } else if (mode.equals("nonmana")) {
                shown = t.addCardToZone("Street Wraith", other, ZoneType.Hand);
                t.addCard("Flying Men", other);
            }
            Card spy = t.addCardToZone("Sorcerous Spyglass", p, ZoneType.Hand);
            if (!t.cast(spy, p, null)) throw new AssertionError(mode);
            t.finishStack(g);
            Card onBoard = g.findById(spy.getId());
            boolean seen =
                    shown != null
                            && AiCardMemory.isRememberedCard(
                                    p, shown, AiCardMemory.MemorySet.REVEALED_CARDS);
            boolean unseen =
                    hidden != null
                            && AiCardMemory.isRememberedCard(
                                    p, hidden, AiCardMemory.MemorySet.REVEALED_CARDS);
            if (onBoard.getChosenPlayer() != null)
                throw new AssertionError("opponent selection was retained");
            System.out.printf(
                    "TRACE spyglass-%s|%s|%b|%b%n", mode, onBoard.getNamedCard(), seen, unseen);
        }
    }

    static void run(CastingTrace t) {
        payment(t);
        spyglass(t);
        for (Case c :
                List.of(
                        new Case("Goblin Bombardment", ZoneType.Battlefield, false),
                        new Case("Flooded Strand", ZoneType.Battlefield, false),
                        new Case("Jace Beleren", ZoneType.Battlefield, false),
                        new Case("Street Wraith", ZoneType.Hand, false),
                        new Case("Hellspark Elemental", ZoneType.Graveyard, false),
                        new Case("Simian Spirit Guide", ZoneType.Hand, true),
                        new Case("Island", ZoneType.Battlefield, true),
                        new Case("Chromatic Sphere", ZoneType.Battlefield, false),
                        new Case("Chromatic Star", ZoneType.Battlefield, true),
                        new Case("Ash Barrens", ZoneType.Hand, false),
                        new Case("Ash Barrens", ZoneType.Battlefield, true))) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
            Card target = t.addCardToZone(c.name, p, c.zone);
            Card own = t.addCardToZone(c.name, other, c.zone);
            Card n = t.addCard("Pithing Needle", other);
            SpellAbility sa =
                    target.getSpellAbilities().stream()
                            .filter(a -> a.isActivatedAbility() && a.isManaAbility() == c.mana)
                            .findFirst()
                            .orElseThrow(() -> new AssertionError(c));
            SpellAbility same =
                    own.getSpellAbilities().stream()
                            .filter(a -> a.isActivatedAbility() && a.isManaAbility() == c.mana)
                            .findFirst()
                            .orElseThrow();
            n.addNamedCard("Mountain");
            boolean before = allowed(sa, target, p);
            n.addNamedCard(c.name);
            boolean named = allowed(sa, target, p), both = allowed(same, own, other);
            n.phase(false);
            boolean phased = allowed(sa, target, p);
            n.phase(false);
            boolean back = allowed(sa, target, p);
            g.getAction().moveTo(ZoneType.Hand, n, null, null);
            System.out.printf(
                    "TRACE needle-%s-%s-%b|%b|%b|%b|%b|%b|%b%n",
                    c.name,
                    c.zone,
                    c.mana,
                    before,
                    named,
                    both,
                    phased,
                    back,
                    allowed(sa, target, p));
        }
        for (String mode :
                List.of(
                        "outlet",
                        "fetch",
                        "mana",
                        "cycling",
                        "library-mana",
                        "key-card",
                        "fallback")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), opp = g.getPlayers().get(0);
            p.setTeam(1);
            opp.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCard("Plains", p);
            switch (mode) {
                case "outlet" -> {
                    t.addCard("Goblin Bombardment", opp);
                    t.addCard("Flying Men", opp);
                }
                case "fetch" -> {
                    t.addCard("Flooded Strand", opp);
                    t.addCard("Island", opp);
                }
                case "mana" -> t.addCard("Llanowar Elves", opp);
                case "cycling" -> t.addCardToZone("Street Wraith", opp, ZoneType.Hand);
                case "library-mana" -> {
                    t.addCard("Chromatic Sphere", opp);
                    t.addCard("Chromatic Star", opp);
                }
                case "key-card" -> {
                    t.addCard("Jace Beleren", opp);
                    t.addCard("Goblin Bombardment", opp);
                    opp.getRegisteredPlayer().getDeck().addKeyCard("Goblin Bombardment");
                }
            }
            Card n = t.addCardToZone("Pithing Needle", p, ZoneType.Hand);
            if (!t.cast(n, p, null)) throw new AssertionError(mode);
            t.finishStack(g);
            System.out.printf(
                    "TRACE needle-choice-%s|%s%n", mode, g.findById(n.getId()).getNamedCard());
        }
    }
}
