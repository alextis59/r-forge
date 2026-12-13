package forge.ai;

import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.effects.CharmEffect;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;

final class BurnTrace {
  private static void state(String mode, String step, Game g, Player p, Player q) {
    var library = q.getCardsIn(ZoneType.Library).stream().map(Card::getName).toList();
    var hand = q.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
    var board =
        q.getCardsIn(ZoneType.Battlefield).stream()
            .filter(c -> c.isCreature() || c.isPlaneswalker())
            .map(
                c ->
                    c.getName()
                        + "/"
                        + c.getDamage()
                        + "/"
                        + c.getCounters(CounterEnumType.LOYALTY))
            .sorted()
            .collect(Collectors.joining(","));
    System.out.println(
        "TRACE burn-"
            + mode
            + "-"
            + step
            + "|"
            + g.getStack().size()
            + "|"
            + p.getLife()
            + "|"
            + q.getLife()
            + "|"
            + String.join(",", library)
            + "|"
            + String.join(",", hand)
            + "|"
            + board);
  }

  static void run(CastingTrace t) {
    for (String mode : List.of("land", "spell", "empty", "double", "remove", "stifle", "walker")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      Card guide = t.addCard("Goblin Guide", p);
      Card second = mode.equals("double") ? t.addCard("Goblin Guide", p) : null;
      if (!mode.equals("empty"))
        t.addCardToZone(mode.equals("spell") ? "Shock" : "Forest", q, ZoneType.Library);
      if (second != null) t.addCardToZone("Shock", q, ZoneType.Library);
      Card walker = null;
      if (mode.equals("walker")) {
        walker = t.addCard("Garruk Wildspeaker", q);
        walker.addCounterInternal(CounterEnumType.LOYALTY, 3, q, false, null, null);
      }
      if (mode.equals("stifle")) t.addCard("Island", q);
      g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
      Combat combat = new Combat(p);
      g.getPhaseHandler().setCombat(combat);
      combat.addAttacker(guide, walker == null ? q : walker);
      if (second != null) combat.addAttacker(second, q);
      t.finishSpyAction(g);
      for (Card attacker : combat.getAttackers())
        CombatUtil.checkDeclaredAttacker(g, attacker, combat, true);
      t.finishSpyAction(g);
      state(mode, "attack", g, p, q);
      if (mode.equals("remove")) g.getAction().moveToHand(guide, null);
      if (mode.equals("stifle")) {
        var ability = g.getStack().peekAbility();
        if (!t.cast(
            t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(ability)))
          throw new AssertionError(mode);
      }
      if (second != null) {
        g.getStack().resolveStack();
        t.finishSpyAction(g);
        state(mode, "once", g, p, q);
      }
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
    }
    for (String mode :
        List.of(
            "gain-self",
            "gain-foe",
            "prevent-player",
            "prevent-bear",
            "prevent-walker",
            "prevent-unpreventable",
            "spike-player",
            "spike-walker",
            "spike-blink")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      t.addCard("Plains", p);
      t.addCards("Mountain", 3, p);
      t.addCardToZone("Forest", q, ZoneType.Library);
      Card bear = t.addCard("Grizzly Bears", q);
      Card walker = t.addCard("Garruk Wildspeaker", q);
      walker.addCounterInternal(CounterEnumType.LOYALTY, 3, q, false, null, null);
      if (mode.equals("prevent-unpreventable")) t.addCard("Everlasting Torment", p);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, false);
      t.finishSpyAction(g);
      GameEntity target =
          mode.equals("gain-self")
              ? p
              : mode.endsWith("bear")
                  ? bear
                  : mode.endsWith("walker") || mode.endsWith("blink") ? walker : q;
      if (mode.startsWith("spike")) {
        if (!t.cast(
            t.addCardToZone("Lava Spike", p, ZoneType.Hand), p, sa -> sa.getTargets().add(target)))
          throw new AssertionError(mode);
        if (mode.endsWith("blink")) g.getAction().moveToHand(walker, null);
      } else {
        var salve = t.addCardToZone("Healing Salve", p, ZoneType.Hand).getFirstSpellAbility();
        salve.setActivatingPlayer(p);
        var chosen = CharmEffect.makePossibleOptions(salve).get(mode.startsWith("gain") ? 0 : 1);
        salve.setChosenList(new ArrayList<>(List.of(chosen)));
        if (!((PlayerControllerAi) p.getController())
            .playWithRollback(salve, sa -> sa.getSubAbility().getTargets().add(target)))
          throw new AssertionError(mode);
      }
      state(mode, "cast", g, p, q);
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
      if (mode.startsWith("prevent")) {
        for (int i = 0; i < 2; i++) {
          if (!t.cast(
              t.addCardToZone("Shock", p, ZoneType.Hand), p, sa -> sa.getTargets().add(target)))
            throw new AssertionError(mode);
          t.finishStack(g);
          state(mode, "shock" + i, g, p, q);
        }
      }
    }
  }
}
