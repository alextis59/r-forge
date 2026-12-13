package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.stream.Collectors;

final class BlitzTrace {
    private static void trace(String mode, String step, Game g, Player p, String name) {
        Card host =
                p.getCreaturesInPlay().stream()
                        .filter(c -> c.getName().equals(name))
                        .findFirst()
                        .orElse(null);
        String body =
                host == null
                        ? "-"
                        : host.getAmountOfKeyword(Keyword.BLITZ)
                                + "/"
                                + host.hasKeyword(Keyword.HASTE)
                                + "/"
                                + host.getNetPower()
                                + "/"
                                + host.getNetToughness();
        String hand =
                p.getCardsIn(ZoneType.Hand).stream()
                        .map(Card::getName)
                        .sorted()
                        .collect(Collectors.joining(","));
        String grave =
                p.getCardsIn(ZoneType.Graveyard).stream()
                        .map(Card::getName)
                        .sorted()
                        .collect(Collectors.joining(","));
        System.out.println(
                "TRACE blitz-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + p.getLife()
                        + "|"
                        + p.getLandsInPlay().stream().filter(Card::isTapped).count()
                        + "|"
                        + body
                        + "|"
                        + hand
                        + "|"
                        + grave
                        + "|"
                        + p.getCardsIn(ZoneType.Exile).size()
                        + "|"
                        + g.getStack().size());
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "regular",
                        "granted",
                        "removed-on-stack",
                        "removed-after",
                        "stifle-sac",
                        "stifle-draw",
                        "exile",
                        "discount",
                        "underdog",
                        "sabin",
                        "sabin-granted",
                        "below",
                        "enemy",
                        "counterspell",
                        "riot",
                        "riot-underdog",
                        "rogue-token",
                        "treasure-token",
                        "rhino-token")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            boolean riot = mode.startsWith("riot");
            q.setLife(riot ? 2 : 20, null);
            boolean grave = mode.equals("underdog") || mode.equals("sabin");
            boolean printed = grave || mode.endsWith("-token") || mode.equals("riot-underdog");
            String name =
                    switch (mode) {
                        case "underdog", "riot-underdog" -> "Tenacious Underdog";
                        case "sabin", "sabin-granted" -> "Sabin, Master Monk";
                        case "below" -> "Grizzly Bears";
                        case "rogue-token" -> "Girder Goons";
                        case "treasure-token" -> "Riveteers Requisitioner";
                        case "rhino-token" -> "Workshop Warchief";
                        default -> "Serra Angel";
                    };
            Card h =
                    printed
                            ? null
                            : t.addCard("Henzie \"Toolbox\" Torre", mode.equals("enemy") ? q : p);
            if (mode.equals("discount")) {
                Card commander = t.addCardToZone("Isamaru, Hound of Konda", p, ZoneType.Command);
                p.addCommander(commander);
                p.incCommanderCast(commander);
                p.incCommanderCast(commander);
            }
            if (riot) t.addCard("Rhythm of the Wild", p);
            if (mode.equals("exile")) t.addCard("Kalitas, Traitor of Ghet", q);
            String land =
                    switch (mode) {
                        case "underdog", "riot-underdog", "rogue-token" -> "Swamp";
                        case "rhino-token" -> "Forest";
                        case "sabin", "sabin-granted", "treasure-token" -> "Mountain";
                        default -> "Plains";
                    };
            t.addCards(land, mode.equals("discount") ? 3 : mode.equals("rhino-token") ? 6 : 5, p);
            t.addCards("Island", 2, q);
            t.addCardToZone("Wastes", p, ZoneType.Library);
            Card card = t.addCardToZone(name, p, grave ? ZoneType.Graveyard : ZoneType.Hand);
            if (mode.equals("sabin")) t.addCardToZone("Forest", p, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(riot ? PhaseType.MAIN1 : PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            List<SpellAbility> abilities = card.getAllPossibleAbilities(p, true);
            boolean unable = mode.equals("enemy") || mode.equals("below");
            SpellAbility blitz =
                    abilities.stream()
                            .filter(SpellAbility::isBlitz)
                            .filter(sa -> !mode.equals("sabin-granted") || !sa.isIntrinsic())
                            .findFirst()
                            .orElse(null);
            if (unable) {
                boolean paid = false;
                if (blitz != null) {
                    blitz.setActivatingPlayer(p);
                    paid = ((PlayerControllerAi) p.getController()).playWithRollback(blitz, null);
                }
                System.out.println("TRACE blitz-" + mode + "-legal|" + paid);
                continue;
            }
            if (mode.equals("regular")) {
                if (!t.cast(card, p, null)) throw new AssertionError(mode);
            } else {
                if (blitz == null) throw new AssertionError(mode + " missing ability");
                blitz.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController()).playWithRollback(blitz, null))
                    throw new AssertionError(mode + " unpaid");
            }
            trace(mode, "cast", g, p, name);
            if (mode.equals("counterspell")) {
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Counterspell", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            if (mode.equals("removed-on-stack")
                    && !t.cast(
                            t.addCardToZone("Unsummon", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(h))) throw new AssertionError(mode);
            t.finishStack(g);
            if (mode.equals("removed-after")) {
                if (!t.cast(
                        t.addCardToZone("Unsummon", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(h))) throw new AssertionError(mode);
                t.finishStack(g);
            }
            trace(mode, "resolved", g, p, name);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            if (!g.getPhaseHandler()
                    .devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g)))
                throw new AssertionError(mode);
            t.finishSpyAction(g);
            trace(mode, "end", g, p, name);
            if (mode.equals("stifle-sac")) {
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            if (!g.getStack().isEmpty()) {
                g.getStack().resolveStack();
                t.finishSpyAction(g);
            }
            trace(mode, "first", g, p, name);
            if (mode.equals("stifle-draw")) {
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode, "done", g, p, name);
            if (mode.endsWith("-token")) {
                String tokens =
                        p.getCardsIn(ZoneType.Battlefield).stream()
                                .filter(Card::isToken)
                                .map(c -> c.getName() + "/" + c.isTapped())
                                .collect(Collectors.joining(","));
                System.out.println("TRACE blitz-" + mode + "-tokens|" + tokens);
            }
        }
    }
}
