import forge.GuiDesktop;
import forge.gui.GuiBase;
import org.testng.TestNG;

/** Run desktop service tests which read the platform user agent and Forge preferences. */
public final class DesktopTestNG {
    public static void main(String[] args) {
        GuiBase.setInterface(new GuiDesktop());
        TestNG.main(args);
    }
}
