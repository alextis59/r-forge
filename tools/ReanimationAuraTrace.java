package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class ReanimationAuraTrace {
    private static void state(String mode, String step, Game g, Player p, Player q, String name) {
        List<String> cards = new ArrayList<>();
        for (Player side : List.of(p, q)) {
            for (ZoneType zone : List.of(ZoneType.Battlefield, ZoneType.Graveyard, ZoneType.Exile, ZoneType.Hand)) {
                for (Card c : side.getCardsIn(zone)) {
                    if (!c.getName().equals(name) && !c.getName().equals("Animate Dead")) continue;
                    String record = (side == p ? "1" : "2") + "/" + zone.name() + "/" + c.getName();
                    if (zone == ZoneType.Battlefield && c.isCreature())
                        record += "/" + c.getNetPower() + "/" + c.getNetToughness() + "/" + c.getCounters(CounterEnumType.P1P1);
                    if (zone == ZoneType.Battlefield && c.isAura()) {
                        Card host = c.getEnchantingCard();
                        record += "/" + (host == null ? "-" : host.getZone().getZoneType().name());
                    }
                    if (zone == ZoneType.Exile) record += "/" + c.getCounters(CounterEnumType.TIME);
                    cards.add(record);
                }
            }
        }
        cards.sort(String::compareTo);
        System.out.println("TRACE reanimation-aura-" + mode + "-" + step + "|" + g.getStack().size() + "|" + String.join(",", cards));
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("epoch", "protected", "stifle-entry", "remove-aura", "remove-target", "stifle-sacrifice", "bounce")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.addCards("Swamp", 7, p);
            t.addCards("Plains", 2, q); t.addCards("Island", 2, q);
            String name = mode.equals("protected") ? "White Knight" : "Epochrasite";
            Card host = t.addCardToZone(name, q, ZoneType.Graveyard);
            Card spell = t.addCardToZone("Animate Dead", p, ZoneType.Hand);
            if (!t.cast(spell, p, sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
            if (mode.equals("remove-target")) {
                g.getAction().exile(host, null, AbilityKey.newMap());
                t.finishSpyAction(g);
            }
            g.getStack().resolveStack(); t.finishSpyAction(g);
            state(mode, "entry", g, p, q, name);
            if (mode.equals("stifle-entry")) {
                var trigger = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(trigger)))
                    throw new AssertionError(mode);
            }
            if (mode.equals("remove-aura")) disenchant(t, p, q);
            if (!g.getStack().isEmpty()) { g.getStack().resolveStack(); t.finishSpyAction(g); }
            state(mode, "response", g, p, q, name);
            t.finishStack(g);
            state(mode, "returned", g, p, q, name);
            if (mode.equals("stifle-entry")) {
                g.getAction().exile(host, null, AbilityKey.newMap());
                t.finishSpyAction(g);
            }
            if (List.of("epoch", "stifle-sacrifice", "bounce").contains(mode)) {
                disenchant(t, p, q);
                g.getStack().resolveStack(); t.finishSpyAction(g);
                state(mode, "leave", g, p, q, name);
                if (mode.equals("stifle-sacrifice")) {
                    var trigger = g.getStack().peekAbility();
                    if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(trigger)))
                        throw new AssertionError(mode);
                }
                if (mode.equals("bounce")) {
                    Card body = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
                    if (!t.cast(t.addCardToZone("Unsummon", q, ZoneType.Hand), q, sa -> sa.getTargets().add(body)))
                        throw new AssertionError(mode);
                }
                g.getStack().resolveStack(); t.finishSpyAction(g);
                state(mode, "sacrifice", g, p, q, name);
            }
            t.finishStack(g);
            state(mode, "settled", g, p, q, name);
        }
    }
    private static void disenchant(CastingTrace t, Player p, Player q) {
        Card aura = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Animate Dead")).findFirst().orElseThrow();
        if (!t.cast(t.addCardToZone("Disenchant", q, ZoneType.Hand), q, sa -> sa.getTargets().add(aura)))
            throw new AssertionError("Disenchant");
    }
}
