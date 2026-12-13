package forge.ai;

import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;
import java.util.List;

final class RuleCounterTrace {
  private static void shieldSpells(CastingTrace t) {
    for (String mode : List.of("regular", "double", "prohibit", "blank-first", "blank-later")) {
      var g = t.initAndCreateGame();
      var p = g.getPlayers().get(0);
      t.addCards("Forest", 2, p);
      t.addCards("Island", 2, p);
      t.addCards("Plains", 3, p);
      for (int i = 0; i < 5; i++) t.addCardToZone("Plains", p, ZoneType.Library);
      if (mode.equals("double")) t.addCard("Doubling Season", p);
      if (mode.equals("prohibit")) t.addCard("Solemnity", p);
      if (mode.equals("blank-first")) t.addCard("Humility", p);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      t.finishSpyAction(g);
      t.finishStack(g);
      var creature = t.addCardToZone("Disciplined Duelist", p, ZoneType.Hand);
      if (!t.cast(creature, p, null)) throw new AssertionError(creature);
      t.finishStack(g);
      var body = g.findById(creature.getId());
      int entry = body.getCounters(CounterEnumType.SHIELD);
      if (mode.equals("blank-later")) {
        t.addCard("Humility", p);
        t.finishSpyAction(g);
      }
      var boon = t.addCardToZone("Boon of Safety", p, ZoneType.Hand);
      if (!t.cast(boon, p, sa -> sa.getTargets().add(body))) throw new AssertionError(boon);
      t.finishStack(g);
      System.out.printf(
          "TRACE shield-spells-%s|%d|%d|%b%n",
          mode,
          entry,
          body.getCounters(CounterEnumType.SHIELD),
          body.hasKeyword(forge.game.keyword.Keyword.DOUBLE_STRIKE));
    }
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of(
            "damage",
            "unpreventable",
            "lethal-unpreventable",
            "destroy",
            "destroy-no-regen",
            "bounce",
            "untap",
            "finality",
            "sacrifice",
            "blanked")) {
      var g = t.initAndCreateGame();
      var p = g.getPlayers().get(0);
      var q = g.getPlayers().get(1);
      t.addCards("Swamp", 6, q);
      t.addCards("Mountain", 6, q);
      t.addCards("Island", 4, q);
      t.addCards("Forest", 4, q);
      if (mode.endsWith("unpreventable")) t.addCard("Leyline of Punishment", q);
      var c = t.addCard(mode.equals("lethal-unpreventable") ? "Grizzly Bears" : "Serra Angel", p);
      if (mode.equals("blanked")) t.addCard("Humility", p);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, q);
      t.finishSpyAction(g);
      t.finishStack(g);
      var kind =
          switch (mode) {
            case "untap" -> CounterEnumType.STUN;
            case "finality", "sacrifice" -> CounterEnumType.FINALITY;
            default -> CounterEnumType.SHIELD;
          };
      if (mode.equals("untap")) c.setTapped(true);
      int base = c.getReplacementEffects().size();
      c.addCounterInternal(kind, 2, p, false, null, null);
      String spell =
          switch (mode) {
            case "damage", "unpreventable", "lethal-unpreventable", "blanked" -> "Shock";
            case "destroy", "finality" -> "Murder";
            case "destroy-no-regen" -> "Terror";
            case "bounce" -> "Unsummon";
            case "untap" -> "Burst of Strength";
            case "sacrifice" -> "Diabolic Edict";
            default -> throw new AssertionError(mode);
          };
      for (int i = 0; i < 3; i++) {
        Card body = g.findById(c.getId());
        System.out.printf(
            "TRACE status-counters-%s|%d|%s|%d|%d|%d|%b%n",
            mode,
            i,
            body.getZone().getZoneType(),
            body.getCounters(kind),
            body.getReplacementEffects().size() - base,
            body.getDamage(),
            body.isTapped());
        if (i == 2 || !body.isInZone(ZoneType.Battlefield)) break;
        var card = t.addCardToZone(spell, q, ZoneType.Hand);
        if (!t.cast(
            card,
            q,
            sa -> {
              if (mode.equals("sacrifice")) sa.getTargets().add(p);
              else sa.getTargets().add(body);
            })) throw new AssertionError(spell);
        t.finishStack(g);
      }
    }
    shieldSpells(t);
  }
}
