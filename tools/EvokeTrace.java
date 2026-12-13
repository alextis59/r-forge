package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class EvokeTrace {
  private static void state(String mode, String step, Game g, Player p, Player q) {
    List<String> fields = new ArrayList<>();
    for (Player s : List.of(p, q)) {
      for (ZoneType z :
          List.of(ZoneType.Hand, ZoneType.Graveyard, ZoneType.Exile, ZoneType.Library)) {
        var names = s.getCardsIn(z).stream().map(Card::getName);
        fields.add(String.join(",", (z == ZoneType.Library ? names : names.sorted()).toList()));
      }
      fields.add(
          String.join(",", s.getCreaturesInPlay().stream().map(Card::getName).sorted().toList()));
      fields.add(Long.toString(s.getLandsInPlay().stream().filter(Card::isTapped).count()));
    }
    System.out.println(
        "TRACE evoke-"
            + mode
            + "-"
            + step
            + "|"
            + g.getStack().size()
            + "|"
            + String.join("|", fields));
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of(
            "regular",
            "evoke",
            "pan",
            "hush",
            "remove",
            "stifle",
            "counter",
            "remand",
            "lapse",
            "remand-flashback",
            "lapse-flashback",
            "remand-herald",
            "lapse-herald",
            "remand-fizzle")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      for (int i = 0; i < 6; i++) t.addCardToZone("Plains", p, ZoneType.Library);
      for (int i = 0; i < 2; i++) t.addCardToZone("Forest", q, ZoneType.Library);
      t.addCards("Island", 5, p);
      t.addCards("Island", 3, q);
      if (mode.equals("pan")) t.addCard("Panharmonicon", p);
      if (mode.equals("hush")) t.addCard("Hushbringer", q);
      if (mode.endsWith("herald")) t.addCard("Gaea's Herald", q);
      boolean flashback = mode.endsWith("flashback");
      boolean evoked = !flashback && !mode.equals("regular");
      Card original =
          t.addCardToZone(
              flashback ? "Think Twice" : "Mulldrifter",
              p,
              flashback ? ZoneType.Graveyard : ZoneType.Hand);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, false);
      t.finishSpyAction(g);
      var sa =
          (flashback ? original.getAllPossibleAbilities(p, true) : original.getSpellAbilities())
              .stream()
                  .filter(a -> a.isSpell() && (flashback ? a.isFlashback() : a.isEvoke() == evoked))
                  .findFirst()
                  .orElseThrow();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, null))
        throw new AssertionError(mode);
      state(mode, "cast", g, p, q);
      SpellAbility target = g.getStack().peekAbility();
      if (mode.startsWith("remand") || mode.startsWith("lapse") || mode.equals("counter")) {
        String name =
            mode.startsWith("remand")
                ? "Remand"
                : mode.startsWith("lapse") ? "Memory Lapse" : "Counterspell";
        if (!t.cast(t.addCardToZone(name, q, ZoneType.Hand), q, a -> a.getTargets().add(target)))
          throw new AssertionError(mode);
        if (mode.endsWith("fizzle")) {
          if (!t.cast(
              t.addCardToZone("Counterspell", p, ZoneType.Hand),
              p,
              a -> a.getTargets().add(target))) throw new AssertionError(mode);
        }
        state(mode, "answer", g, p, q);
      }
      g.getStack().resolveStack();
      t.finishSpyAction(g);
      state(mode, "first", g, p, q);
      if (mode.equals("remove")) g.getAction().moveToHand(g.getCardState(original, null), null);
      if (mode.equals("stifle")) {
        var sacrifice =
            java.util.stream.StreamSupport.stream(g.getStack().spliterator(), false)
                .map(i -> i.getSpellAbility())
                .filter(
                    a ->
                        a instanceof forge.game.trigger.WrappedAbility w
                            && w.getWrappedAbility().getApi()
                                == forge.game.ability.ApiType.Sacrifice)
                .findFirst()
                .orElseThrow();
        if (!t.cast(
            t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(sacrifice)))
          throw new AssertionError(mode);
      }
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
    }
    grief(t);
  }

  private static void grief(CastingTrace t) {
    for (String mode :
        List.of(
            "grief-regular",
            "grief-pitch",
            "grief-land",
            "grief-remove",
            "grief-stifle",
            "grief-counter")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      boolean pitch = !mode.equals("grief-regular");
      if (!pitch) t.addCards("Swamp", 4, p);
      t.addCards("Island", 2, q);
      for (Player seat : List.of(p, q)) t.addCardToZone("Plains", seat, ZoneType.Library);
      t.addCardToZone("Gravedigger", p, ZoneType.Hand);
      Card grief = t.addCardToZone("Grief", p, ZoneType.Hand);
      t.addCardToZone("Forest", q, ZoneType.Hand);
      if (!mode.equals("grief-land")) t.addCardToZone("Serra Angel", q, ZoneType.Hand);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, false);
      t.finishSpyAction(g);
      var sa =
          grief.getSpellAbilities().stream()
              .filter(a -> a.isSpell() && a.isEvoke() == pitch)
              .findFirst()
              .orElseThrow();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, null))
        throw new AssertionError(mode);
      state(mode, "cast", g, p, q);
      if (mode.equals("grief-counter")) {
        var spell = g.getStack().peekAbility();
        if (!t.cast(
            t.addCardToZone("Counterspell", q, ZoneType.Hand), q, a -> a.getTargets().add(spell)))
          throw new AssertionError(mode);
      }
      g.getStack().resolveStack();
      t.finishSpyAction(g);
      state(mode, "first", g, p, q);
      if (mode.equals("grief-remove")) g.getAction().moveToHand(g.getCardState(grief, null), null);
      if (mode.equals("grief-stifle")) {
        var discard =
            java.util.stream.StreamSupport.stream(g.getStack().spliterator(), false)
                .map(i -> i.getSpellAbility())
                .filter(
                    a ->
                        a instanceof forge.game.trigger.WrappedAbility w
                            && w.getWrappedAbility().getApi() == forge.game.ability.ApiType.Discard)
                .findFirst()
                .orElseThrow();
        if (!t.cast(
            t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(discard)))
          throw new AssertionError(mode);
      }
      t.finishStack(g);
      state(mode, "resolved", g, p, q);
    }
  }
}
