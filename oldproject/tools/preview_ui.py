"""Рендерит главное окно оффскрин и сохраняет скриншот: tools/ui_preview.png."""
import os
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "src"))


def main():
    # Временный APPDATA: превью не должно трогать реальные config.json и app.log
    with tempfile.TemporaryDirectory(prefix="dota_silencer_preview_") as temp_appdata:
        os.environ["APPDATA"] = temp_appdata

        from PyQt6.QtCore import Qt
        from PyQt6.QtWidgets import QApplication

        from app import App
        from core.path_finder import PathFinder
        from ui.styles import DARK_THEME
        from utils.logger import GUILogger

        # Без установленной Dota 2 _init_path открывает модальный диалог и вешает превью
        PathFinder.find = lambda self: Path(r"C:\Steam\steamapps\common\dota 2 beta")

        app = QApplication(sys.argv)
        app.setStyleSheet(DARK_THEME)

        window = App()
        window.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen, True)
        window.show()
        app.processEvents()

        out = Path(__file__).parent / "ui_preview.png"
        window.grab().save(str(out), "PNG")
        print(f"OK: {out}")

        # Закрываем файловый обработчик лога, иначе временный app.log
        # остаётся заблокированным и TemporaryDirectory не может его удалить.
        logger = GUILogger._instance
        if logger is not None:
            for handler in list(logger.logger.handlers):
                logger.logger.removeHandler(handler)
                handler.close()


if __name__ == "__main__":
    main()
