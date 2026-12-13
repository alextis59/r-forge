package forge.ai;

import forge.card.ColorSet;
import forge.card.MagicColor;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.stream.Collectors;

final class GraveyardExilerTrace {
    private static String names(Player p, ZoneType z) {
        return p.getCardsIn(z).stream()
                .map(Card::getName)
                .sorted()
                .collect(Collectors.joining(","));
    }

    private static String state(Player p) {
        List<String> creatures = new ArrayList<>(), mana = new ArrayList<>();
        for (Card c : p.getCreaturesInPlay())
            creatures.add(
                    c.getName()
                            + "/"
                            + c.getNetPower()
                            + "/"
                            + c.getNetToughness()
                            + "/"
                            + c.isTapped());
        Collections.sort(creatures);
        for (byte b :
                new byte[] {
                    MagicColor.WHITE,
                    MagicColor.BLUE,
                    MagicColor.BLACK,
                    MagicColor.RED,
                    MagicColor.GREEN
                }) mana.add("" + p.getManaPool().getAmountOfColor(b));
        return p.getLife()
                + "|"
                + String.join("/", mana)
                + "|"
                + String.join(",", creatures)
                + "|"
                + names(p, ZoneType.Graveyard)
                + "|"
                + names(p, ZoneType.Exile);
    }

    private static void trace(String mode, String step, Game g, Player p, Player q) {
        System.out.println(
                "TRACE exiler-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + g.getStack().size()
                        + "|"
                        + state(p)
                        + "|"
                        + state(q));
    }

    private static void activate(Player p, Card host, Card target) {
        for (SpellAbility a : host.getSpellAbilities()) {
            if (!a.isActivatedAbility() || !a.usesTargeting()) continue;
            a.setActivatingPlayer(p);
            if (a.canTarget(target)
                    && ((PlayerControllerAi) p.getController())
                            .playWithRollback(a, sa -> sa.getTargets().add(target))) return;
        }
        throw new AssertionError(host + " targeting " + target);
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "white",
                        "blue",
                        "black",
                        "red",
                        "green",
                        "drain",
                        "gain",
                        "stifle",
                        "source-gone",
                        "competing",
                        "reanimate",
                        "token",
                        "token-source-gone")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            String name = mode.startsWith("token") ? "Cemetery Reaper" : "Deathrite Shaman";
            String victim =
                    switch (mode) {
                        case "drain" -> "Lightning Bolt";
                        case "gain", "competing", "reanimate", "token", "token-source-gone" ->
                                "Serra Angel";
                        default -> "Forest";
                    };
            Card host = t.addCard(name, p);
            host.setSickness(false);
            Card other = mode.equals("competing") ? t.addCard(name, q) : null;
            if (other != null) other.setSickness(false);
            for (Player who : List.of(p, q)) {
                t.addCards("Bayou", 4, who);
                t.addCards("Underground Sea", 2, who);
            }
            Card target = t.addCardToZone(victim, q, ZoneType.Graveyard);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            if (mode.equals("reanimate")) {
                t.addCard("Vedalken Orrery", q);
                t.finishSpyAction(g);
                if (!t.cast(
                        t.addCardToZone("Reanimate", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
                trace(mode, "spell", g, p, q);
            }
            activate(p, host, target);
            trace(mode, "activated", g, p, q);
            if (mode.equals("source-gone")
                    || mode.equals("token-source-gone")
                    || mode.equals("stifle")) {
                boolean ok;
                if (mode.equals("stifle")) {
                    var top = g.getStack().peekAbility();
                    ok =
                            t.cast(
                                    t.addCardToZone("Stifle", q, ZoneType.Hand),
                                    q,
                                    sa -> sa.getTargets().add(top));
                } else {
                    ok =
                            t.cast(
                                    t.addCardToZone("Murder", q, ZoneType.Hand),
                                    q,
                                    sa -> sa.getTargets().add(host));
                }
                if (!ok) throw new AssertionError(mode);
                trace(mode, "responded", g, p, q);
            } else if (other != null) {
                activate(q, other, target);
                trace(mode, "responded", g, p, q);
            }
            byte color =
                    switch (mode) {
                        case "blue" -> MagicColor.BLUE;
                        case "black" -> MagicColor.BLACK;
                        case "red", "source-gone" -> MagicColor.RED;
                        case "green" -> MagicColor.GREEN;
                        default -> MagicColor.WHITE;
                    };
            int n = 0;
            while (!g.getStack().isEmpty()) {
                p.runWithController(
                        () -> {
                            g.getStack().resolveStack();
                            t.finishSpyAction(g);
                        },
                        new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                            @Override
                            public byte chooseColor(
                                    String prompt, SpellAbility sa, ColorSet choices) {
                                return color;
                            }
                        });
                trace(mode, "resolved-" + n++, g, p, q);
            }
        }
    }
}
