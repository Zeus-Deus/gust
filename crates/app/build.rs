use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    // QML lives in the repo's ui/ directory (AGENTS.md). `crates/app/ui` is a
    // symlink to it so the paths handed to cxx-qt-build stay INSIDE the crate:
    // the path string becomes the resource alias verbatim, and a "../../ui/x"
    // alias would resolve to a bogus qrc URL that fails to load at runtime.
    let views = [
        "ui/Main.qml",
        "ui/Pane.qml",
        "ui/EmptyState.qml",
        "ui/FileNameTip.qml",
        "ui/QuickLook.qml",
        "ui/RowsView.qml",
        "ui/IconGridView.qml",
        "ui/TileLayout.qml",
        "ui/TileHeading.qml",
        "ui/SearchPanel.qml",
        "ui/FolderPreview.qml",
        "ui/EdgeGrip.qml",
        "ui/GridThumbnail.qml",
        "ui/ColumnsView.qml",
        "ui/Sidebar.qml",
        "ui/Breadcrumbs.qml",
        "ui/HintStrip.qml",
        "ui/CommandPalette.qml",
        "ui/ConfirmDialog.qml",
        "ui/ScrollIndicator.qml",
        "ui/TextPrompt.qml",
        "ui/JobDrawer.qml",
        "ui/ContextMenu.qml",
        "ui/ConflictDialog.qml",
        "ui/InterruptedNotice.qml",
        "ui/SettingsPanel.qml",
        "ui/ChooserBar.qml",
        "ui/ChooserFooter.qml",
        "ui/TrashPanel.qml",
        "ui/RecentPanel.qml",
        "ui/KeyMapPanel.qml",
        "ui/RubberBand.qml",
        "ui/WheelScroll.qml",
        "ui/ViewportAnchor.qml",
        "ui/FileIcon.qml",
        "ui/Emblem.qml",
        "ui/Glyph.qml",
        "ui/BarButton.qml",
        "ui/TabPathTip.qml",
        "ui/DragTarget.qml",
        "ui/ConnectPanel.qml",
        "ui/DeviceSharingPanel.qml",
        "ui/SharingButton.qml",
        "ui/RenameCard.qml",
        "ui/PermissionsDialog.qml",
        "ui/TagDots.qml",
        "ui/PushButton.qml",
        "ui/FileFacts.qml",
        "ui/FileColumns.qml",
        "ui/DriveCard.qml",
        "ui/SpaceBar.qml",
        "ui/SelectionBar.qml",
        "ui/Sheet.qml",
        "ui/SheetRow.qml",
        "ui/TickBox.qml",
        "ui/Toast.qml",
        "ui/TagRow.qml",
    ];

    let mut module = QmlModule::new("com.gust.app").qml_files(views);
    // Tokens is a singleton: one theme source for the whole UI.
    // QmlFile is constructed via From<AsRef<Path>>, not an inherent `new`.
    module = module.qml_file(QmlFile::from("ui/Tokens.qml").singleton(true));
    module = module.qml_file(QmlFile::from("ui/Icons.qml").singleton(true));

    CxxQtBuilder::new_qml_module(module)
        .qrc_resources(["ui/icons/gust-icons.ttf"])
        .files(["src/bridge.rs"])
        .include_dir("include")
        .cpp_file("src/model_probe.cpp")
        .qt_module("Quick")
        .qt_module("Gui")
        .build();
}
