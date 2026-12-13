package forge.ai;

import forge.ai.simulation.GameSimulator;
import forge.ai.simulation.SpellAbilityPicker;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;
import java.util.stream.Collectors;

final class SpellLandTrace {
    private static void land(CastingTrace t, String name, String origin, int hosts) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        Player opponent = g.getPlayers().get(0);
        p.setTeam(0);
        opponent.setTeam(1);
        p.setLife(20, null);
        opponent.setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        if ((hosts & 1) != 0) t.addCard("Grizzly Bears", p);
        if ((hosts & 2) != 0) t.addCard("Hill Giant", opponent);
        ZoneType zone = ZoneType.Hand;
        if (origin.equals("graveyard")) {
            t.addCard("Crucible of Worlds", p);
            zone = ZoneType.Graveyard;
        }
        if (origin.equals("exile")) {
            t.addCards("Mountain", 2, p);
            zone = ZoneType.Library;
        }
        Card c = t.addCardToZone(name, p, zone);
        t.finishSpyAction(g);
        if (origin.equals("exile")) {
            if (!t.cast(t.addCardToZone("Abbot of Keral Keep", p, ZoneType.Hand), p, null))
                throw new AssertionError(name);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            t.finishStack(g);
        }
        var lands =
                new SpellAbilityPicker(p)
                        .getCandidateSpellsAndAbilities().stream()
                                .filter(
                                        a ->
                                                a.isLandAbility()
                                                        && a.getHostCard().getId() == c.getId())
                                .toList();
        String key = name + "-" + origin + (hosts == 0 ? "" : "-hosts-" + hosts);
        System.out.printf(
                "TRACE spell-land-%s-choices|%s|%d|%b%n",
                key,
                lands.stream()
                        .map(a -> a.toString().replaceFirst(" \\(\\d+\\)$", ""))
                        .sorted()
                        .collect(Collectors.joining(";")),
                c.getCMC(),
                c.isLand());
        SpellAbility ability = lands.get(0);
        ability.setActivatingPlayer(p);
        GameSimulator preview = new GameSimulator(g, p);
        if (!preview.applySpellAbility(ability)) throw new AssertionError(name);
        Card simulated = preview.getSimulatedGameState().findById(c.getId());
        Player actor = preview.getGameCopier().find(p);
        System.out.printf(
                "TRACE spell-land-%s-preview|%s|%s|%d|%d|%d%n",
                key,
                simulated.getName(),
                simulated.getZone().getZoneType(),
                simulated.getCMC(),
                actor.getLandsPlayedThisTurn(),
                actor.getLife());
        ability.resolve();
        t.finishSpyAction(g);
        Card played = g.findById(c.getId());
        String colors =
                played.getManaAbilities().stream()
                        .map(
                                a -> {
                                    a.setActivatingPlayer(p);
                                    return a.getManaPart().mana(a);
                                })
                        .sorted()
                        .collect(Collectors.joining(";"));
        System.out.printf(
                "TRACE spell-land-%s-board|%s|%d|%s|%b|%b|%b|%d|%d%n",
                key,
                played.getName(),
                played.getCMC(),
                colors,
                played.isTapped(),
                played.isBackSide(),
                played.canTransform(null),
                p.getLandsPlayedThisTurn(),
                p.getLife());
        Card bounced = g.getAction().moveToHand(played, null, null);
        System.out.printf(
                "TRACE spell-land-%s-hand|%s|%s|%d|%b%n",
                key,
                bounced.getName(),
                bounced.getCurrentStateName(),
                bounced.getCMC(),
                bounced.getId() == c.getId());
    }

    private static void front(CastingTrace t, String name) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setLife(20, null);
        q.setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        for (String basic : List.of("Plains", "Island", "Swamp", "Mountain", "Forest"))
            t.addCards(basic, 2, p);
        t.addCard("Mountain", q);
        Card bear = t.addCard("Grizzly Bears", p), giant = t.addCard("Hill Giant", q);
        Card grave = t.addCardToZone("Forest", p, ZoneType.Graveyard);
        Card card = t.addCardToZone(name, p, ZoneType.Hand);
        t.finishSpyAction(g);
        if (name.equals("Jwari Disruption")) {
            if (!t.cast(
                    t.addCardToZone("Lightning Bolt", q, ZoneType.Hand),
                    q,
                    a -> a.getTargets().add(p))) throw new AssertionError(name);
            t.finishSpyAction(g);
        }
        Consumer<SpellAbility> choice =
                switch (name) {
                    case "Bala Ged Recovery" -> a -> a.getTargets().add(grave);
                    case "Fell the Profane", "Sink into Stupor", "Song-Mad Treachery" ->
                            a -> a.getTargets().add(giant);
                    case "Glasswing Grace", "Vastwood Fortification" ->
                            a -> a.getTargets().add(bear);
                    case "Bridgeworks Battle", "Khalni Ambush", "Stump Stomp" ->
                            a -> {
                                a.getTargets().add(bear);
                                a.getSubAbility().getTargets().add(giant);
                            };
                    case "Jwari Disruption" -> a -> a.getTargets().add(g.getStack().peekAbility());
                    default -> null;
                };
        if (!t.cast(card, p, choice)) throw new AssertionError("front " + name);
        System.out.printf(
                "TRACE spell-land-%s-cast|%s|%d|%d%n",
                name,
                g.getStack().peekAbility().getHostCard().getName(),
                g.getStack().peekAbility().getHostCard().getCMC(),
                g.getStack().size());
        t.finishSpyAction(g);
        t.finishStack(g);
        if (name.equals("Kazandu Mammoth")) {
            p.playLand(t.addCardToZone("Forest", p, ZoneType.Hand), null);
            t.finishSpyAction(g);
            t.finishStack(g);
        }
        Card end = g.findById(card.getId());
        var creatures = new ArrayList<String>();
        for (Player pl : List.of(p, q))
            for (Card body : pl.getCreaturesInPlay())
                creatures.add(
                        (pl.equals(p) ? "A" : "B")
                                + " "
                                + body.getName()
                                + " "
                                + body.getNetPower()
                                + "/"
                                + body.getNetToughness()
                                + " "
                                + body.getDamage()
                                + " "
                                + body.hasKeyword(Keyword.HASTE)
                                + " "
                                + body.hasKeyword(Keyword.FLYING)
                                + " "
                                + body.hasKeyword(Keyword.LIFELINK));
        creatures.sort(null);
        System.out.printf(
                "TRACE spell-land-%s-resolve|%s|%s|%d|%s|%d%n",
                name,
                end.getName(),
                end.getZone().getZoneType(),
                p.getLife(),
                String.join(";", creatures),
                p.getCardsIn(ZoneType.Hand).size());
    }

    static void run(CastingTrace t, Path names) throws Exception {
        for (String n : Files.readAllLines(names)) {
            for (String zone : List.of("hand", "graveyard", "exile")) {
                land(t, n, zone, 0);
                if (n.equals("Glasswing Grace")) {
                    for (int hosts = 1; hosts <= 3; hosts++) land(t, n, zone, hosts);
                }
            }
            front(t, n);
        }
        for (String spell : List.of("Bridgeworks Battle", "Khalni Ambush")) {
            for (String event :
                    List.of("source-leaves", "opponent-leaves", "deathtouch", "indestructible")) {
                fight(t, spell, event);
            }
        }
        fight(t, "Bridgeworks Battle", "no-opponent");
        for (String spell :
                List.of(
                        "Chelonian Tackle",
                        "Epic Confrontation",
                        "Go for Blood",
                        "Kapow!",
                        "Pounce",
                        "Prey Upon",
                        "Ruthless Predation",
                        "Savage Smash",
                        "Wild Instincts")) {
            fight(t, spell, "resolve");
        }
        for (String row : Files.readAllLines(names.resolveSibling("fight-spells.tsv"))) {
            String[] fields = row.split("\t");
            fight(t, fields[0], fields[1], fields[2], fields[3]);
        }
        for (String spell :
                List.of(
                        "Khalni Ambush",
                        "Bridgeworks Battle",
                        "Epic Confrontation",
                        "Hunt the Weak")) {
            for (PhaseType phase : List.of(PhaseType.MAIN1, PhaseType.MAIN2)) {
                for (String[] board :
                        List.of(
                                new String[] {"Hill Giant", "Grizzly Bears"},
                                new String[] {"Grizzly Bears", "Hill Giant"},
                                new String[] {"Grizzly Bears", "Grizzly Bears"},
                                new String[] {"Grizzly Bears", ""},
                                new String[] {"", "Hill Giant"},
                                new String[] {"Grizzly Bears", "Darksteel Myr"})) {
                    fightDecision(t, spell, phase, board[0], board[1], false, false);
                    fightDecision(t, spell, phase, board[0], board[1], true, false);
                }
            }
        }
        fightDecision(t, "Hunt the Weak", PhaseType.MAIN1, "Grizzly Bears", "Hill Giant", true, true);
        for (String from : List.of("hand", "graveyard", "will")) {
            for (int plains : List.of(0, 5, 6, 7)) {
                for (String extra : List.of("", "Island", "Vizzerdrix")) {
                    decision(t, plains, extra, from);
                }
            }
        }
    }

    private static void fight(CastingTrace t, String spell, String event) {
        fight(
                t,
                spell,
                event,
                event.equals("deathtouch") ? "Vampire Nighthawk" : "Grizzly Bears",
                event.equals("indestructible") ? "Darksteel Myr" : "Hill Giant");
    }

    private static void fight(
            CastingTrace t, String spell, String event, String mine, String other) {
        Game game = t.initAndCreateGame();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        player.setTeam(0);
        opponent.setTeam(1);
        player.setLife(20, null);
        opponent.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        for (String basic : List.of("Plains", "Island", "Swamp", "Mountain", "Forest"))
            t.addCards(basic, 2, player);
        Card source = t.addCard(mine, player);
        Card victim =
                event.equals("no-opponent")
                        ? null
                        : t.addCard(other, event.equals("both-controlled") ? player : opponent);
        Card witness =
                (event.equals("ferocious") || event.equals("witness-leaves"))
                        ? t.addCard("Rumbling Baloth", player)
                        : null;
        Card card = t.addCardToZone(spell, player, ZoneType.Hand);
        t.finishSpyAction(game);
        if (!t.cast(
                card,
                player,
                ability -> {
                    ability.getTargets().add(source);
                    if (victim != null) ability.getSubAbility().getTargets().add(victim);
                })) throw new AssertionError(spell + " " + event);
        if (event.equals("source-leaves")) game.getAction().moveToHand(source, null, null);
        if (event.equals("witness-leaves")) game.getAction().moveToHand(witness, null, null);
        if (event.equals("opponent-leaves")) game.getAction().moveToHand(victim, null, null);
        t.finishSpyAction(game);
        t.finishStack(game);
        System.out.printf(
                "TRACE spell-land-fight-%s-%s|%s|%s|%d%n",
                spell, event, fightBody(game, source), fightBody(game, victim), player.getLife());
    }

    private static String fightBody(Game game, Card original) {
        if (original == null) return "none";
        Card card = game.findById(original.getId());
        ZoneType zone = card.getZone().getZoneType();
        return zone == ZoneType.Battlefield
                ? zone
                        + "/"
                        + card.getNetPower()
                        + "/"
                        + card.getNetToughness()
                        + "/"
                        + card.getDamage()
                        + "/"
                        + card.getCounters(forge.game.card.CounterEnumType.P1P1)
                : zone.toString();
    }

    private static void fightDecision(
            CastingTrace t,
            String spell,
            PhaseType phase,
            String mine,
            String other,
            boolean ready,
            boolean acceptTrade) {
        Game game = t.initAndCreateGame();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        player.setTeam(0);
        opponent.setTeam(1);
        player.setLife(20, null);
        opponent.setLife(20, null);
        game.AI_FLAT_MONTE_CARLO = false;
        t.addCards("Forest", 7, player);
        if (!mine.isEmpty()) t.addCard(mine, player).setSickness(!ready);
        if (!other.isEmpty()) t.addCard(other, opponent).setSickness(true);
        t.addCardToZone(spell, player, ZoneType.Hand);
        for (int i = 0; i < 10; i++) {
            t.addCardToZone("Plains", player, ZoneType.Library);
            t.addCardToZone("Forest", opponent, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(phase, player);
        t.finishSpyAction(game);
        var saved = forge.util.MyRandom.getRandom();
        List<SpellAbility> choices;
        try {
            // Forge's counting wrapper obtains raw words using Random.nextInt().
            // Supply a reproducible stream for each of the two trade outcomes.
            forge.util.MyRandom.setRandom(new java.util.Random(acceptTrade ? 0 : 1));
            choices = ((PlayerControllerAi) player.getController()).chooseSpellAbilityToPlay();
        } finally {
            forge.util.MyRandom.setRandom(saved);
        }
        String decision = "pass";
        if (choices != null && !choices.isEmpty()) {
            if (choices.get(0).isLandAbility()) throw new AssertionError("Unexpected land choice");
            decision = choices.get(0).getHostCard().getName();
        }
        System.out.printf(
                "TRACE spell-land-fight-choice-%s-%d-%s-%s%s%s|%s%n",
                spell,
                phase == PhaseType.MAIN1 ? 1 : 2,
                mine,
                other,
                ready ? "-ready" : "",
                acceptTrade ? "-trade" : "",
                decision);
    }

    private static void decision(CastingTrace t, int plains, String extra, String from) {
        Game game = t.initAndCreateGame();
        Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        player.setTeam(0);
        opponent.setTeam(1);
        player.setLife(20, null);
        opponent.setLife(20, null);
        game.AI_FLAT_MONTE_CARLO = false;
        t.addCards("Plains", plains, player);
        if (from.equals("graveyard")) t.addCard("Crucible of Worlds", player);
        t.addCardToZone(
                "Skyclave Cleric",
                player,
                from.equals("hand") ? ZoneType.Hand : ZoneType.Graveyard);
        if (!extra.isEmpty()) t.addCardToZone(extra, player, ZoneType.Hand);
        for (int i = 0; i < 10; i++) {
            t.addCardToZone("Plains", player, ZoneType.Library);
            t.addCardToZone("Forest", opponent, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN2, player);
        t.finishSpyAction(game);
        if (from.equals("will")) {
            t.addCards("Swamp", 3, player);
            Card will = t.addCardToZone("Yawgmoth's Will", player, ZoneType.Hand);
            if (!t.cast(will, player, null)) throw new AssertionError(will);
            t.finishSpyAction(game);
            t.finishStack(game);
        }
        var choices = ((PlayerControllerAi) player.getController()).chooseSpellAbilityToPlay();
        String action = "pass";
        if (choices != null && !choices.isEmpty()) {
            SpellAbility chosen = choices.get(0);
            action = chosen.getHostCard().getName() + (chosen.isLandAbility() ? "/land" : "/spell");
        }
        System.out.printf("TRACE spell-land-decision-%s-%d-%s|%s%n", from, plains, extra, action);
    }
}
