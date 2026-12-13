package forge.ai;

import forge.ai.simulation.GameCopier;
import forge.ai.simulation.GameSimulator;
import forge.ai.simulation.SpellAbilityPicker;
import forge.card.CardStateName;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

final class PathwayTrace {
    private static String mana(Card card, Player player) {
        if (card.getManaAbilities().size() != 1) throw new AssertionError(card.getName());
        var ability = card.getManaAbilities().get(0);
        ability.setActivatingPlayer(player);
        return ability.getManaPart().mana(ability);
    }

    private static void trace(CastingTrace t, String name, String origin, boolean back) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        p.setLife(20, null);
        g.getPlayers().get(0).setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        ZoneType zone = ZoneType.Hand;
        if (origin.startsWith("yard")) {
            t.addCard("Crucible of Worlds", p);
            if (origin.equals("yard-two")) t.addCard("Ramunap Excavator", p);
            zone = ZoneType.Graveyard;
        } else if (origin.equals("exile")) {
            t.addCards("Mountain", 2, p);
            zone = ZoneType.Library;
        } else if (origin.equals("moon")) {
            t.addCard("Blood Moon", p);
        }
        Card card = t.addCardToZone(name, p, zone);
        t.finishSpyAction(g);
        if (origin.equals("exile")) {
            if (!t.cast(t.addCardToZone("Abbot of Keral Keep", p, ZoneType.Hand), p, null))
                throw new AssertionError(origin);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            t.finishStack(g);
        }
        var candidates =
                new SpellAbilityPicker(p)
                        .getCandidateSpellsAndAbilities().stream()
                                .filter(
                                        a ->
                                                a.isLandAbility()
                                                        && a.getHostCard().getId() == card.getId())
                                .toList();
        String key = name + "-" + origin + "-" + (back ? "back" : "front");
        // Grants with equal timestamps can be visited in a different hash order between runs.
        String options =
                candidates.stream()
                        .map(a -> a.toString().replaceFirst(" \\(\\d+\\)$", ""))
                        .sorted()
                        .collect(java.util.stream.Collectors.joining(";"));
        System.out.printf("TRACE pathway-%s-choices|%s%n", key, options);
        var play =
                candidates.stream()
                        .filter(a -> back == (a.getCardStateName() == CardStateName.Backside))
                        .findFirst()
                        .orElseThrow();
        play.setActivatingPlayer(p);
        GameSimulator preview = new GameSimulator(g, p);
        if (!preview.applySpellAbility(play)) throw new AssertionError("preview");
        Card previewCard = preview.getSimulatedGameState().findById(card.getId());
        System.out.printf(
                "TRACE pathway-%s-preview|%s|%s|%b%n",
                key,
                previewCard.getName(),
                mana(previewCard, previewCard.getController()),
                previewCard.isBackSide());
        play.resolve();
        t.finishSpyAction(g);
        Card body = g.findById(card.getId());
        var copier = new GameCopier(g);
        copier.makeCopy();
        Card simulated = copier.find(body);
        System.out.printf(
                "TRACE pathway-%s-board|%s|%s|%b|%b|%d|%s|%b%n",
                key,
                body.getName(),
                mana(body, p),
                body.isBackSide(),
                body.isTapped(),
                p.getLandsPlayedThisTurn(),
                simulated.getName(),
                simulated.isBackSide());
        var activation = body.getManaAbilities().get(0);
        activation.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(activation, null))
            throw new AssertionError("mana activation " + key);
        t.finishSpyAction(g);
        var pool = new java.util.ArrayList<String>();
        for (byte color : new byte[] {1, 2, 4, 8, 16, 32}) {
            pool.add(Integer.toString(p.getManaPool().getAmountOfColor(color)));
        }
        System.out.printf(
                "TRACE pathway-%s-mana|%s|%b|%d%n",
                key, String.join(",", pool), body.isTapped(), g.getStack().size());
        if (origin.equals("stage")) {
            Card stage = t.addCard("Thespian's Stage", p);
            t.addCards("Plains", 2, p);
            t.finishSpyAction(g);
            var ability =
                    stage.getSpellAbilities().stream()
                            .filter(a -> a.getApi() == forge.game.ability.ApiType.Clone)
                            .findFirst()
                            .orElseThrow();
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController())
                    .playWithRollback(ability, a -> a.getTargets().add(body)))
                throw new AssertionError(origin);
            t.finishSpyAction(g);
            t.finishStack(g);
            System.out.printf(
                    "TRACE pathway-%s-stage|%s|%s|%s|%b%n",
                    key,
                    stage.getName(),
                    mana(stage, p),
                    stage.getCurrentStateName(),
                    stage.canTransform(null));
        }
        Card returned = g.getAction().moveToHand(body, null, null);
        System.out.printf(
                "TRACE pathway-%s-hand|%s|%s|%b|%b%n",
                key,
                returned.getName(),
                returned.getCurrentStateName(),
                returned.isBackSide(),
                returned.getId() == card.getId());
    }

    static void run(CastingTrace t, Path names) throws Exception {
        for (String name : Files.readAllLines(names)) {
            for (boolean back : new boolean[] {false, true}) trace(t, name, "hand", back);
        }
        for (String origin : List.of("yard", "yard-two", "exile", "moon", "stage")) {
            for (boolean back : new boolean[] {false, true})
                trace(t, "Barkchannel Pathway", origin, back);
        }
    }
}
