import { useModals } from "@/state/modals";
import { AddAssetModal } from "./AddAssetModal";
import {
  BackupKeepModal,
  BindSourceModal,
  BudgetModal,
  ConfirmDraftModal,
  DemoteModal,
  GlobalRemoveModal,
  ModeSwitchModal,
  RemoveItemModal,
  RollbackPreviewModal,
  UnregisterModal,
} from "./GovernanceModals";
import {
  ConflictModal,
  DriftModal,
  OnboardModal,
  SecretMigrateModal,
  UpgradeModal,
} from "./WorkflowModals";

/** 统一居中安全确认弹层宿主：所有高危/跨项目/供应链决策均经此 720px/460px 弹层闭环。 */
export function ModalHost() {
  const modal = useModals((s) => s.modal);
  const closeModal = useModals((s) => s.closeModal);

  if (!modal) return null;

  switch (modal.kind) {
    case "add-asset":
      return (
        <AddAssetModal
          defaultProjectRoot={modal.defaultProjectRoot}
          defaultTab={modal.defaultTab}
          asset={modal.asset}
          onClose={closeModal}
        />
      );
    case "onboard":
      return (
        <OnboardModal
          projectRoot={modal.projectRoot}
          projectName={modal.projectName ?? "新项目"}
          projectPathDisplay={modal.projectPath ?? modal.projectRoot}
          onClose={closeModal}
        />
      );
    case "drift":
      return (
        <DriftModal
          projectRoot={modal.projectRoot}
          asset={modal.asset}
          itemName={modal.itemName}
          onClose={closeModal}
        />
      );
    case "upgrade":
      return (
        <UpgradeModal
          projectRoot={modal.projectRoot}
          asset={modal.asset}
          itemName={modal.itemName}
          onClose={closeModal}
        />
      );
    case "conflict":
      return (
        <ConflictModal
          projectRoot={modal.projectRoot}
          asset={modal.asset}
          itemName={modal.itemName}
          globalVer={modal.globalVer}
          projectVer={modal.projectVer}
          onClose={closeModal}
        />
      );
    case "secret-migrate":
      return (
        <SecretMigrateModal findingId={modal.findingId} title={modal.title} onClose={closeModal} />
      );
    case "demote":
      return (
        <DemoteModal
          assets={modal.assets}
          title={modal.title}
          usedByProjects={modal.usedByProjects}
          sharedDir={modal.sharedDir}
          externalWarning={modal.externalWarning}
          onClose={closeModal}
        />
      );
    case "global-remove":
      return <GlobalRemoveModal tool={modal.tool} items={modal.items} onClose={closeModal} />;
    case "backup-keep":
      return (
        <BackupKeepModal
          asset={modal.asset}
          location={modal.location}
          sharedDir={modal.sharedDir}
          findingId={modal.findingId}
          assetKind={modal.assetKind}
          projectRoot={modal.projectRoot}
          onClose={closeModal}
        />
      );
    case "bind-source":
      return (
        <BindSourceModal asset={modal.asset} assetKind={modal.assetKind} onClose={closeModal} />
      );
    case "mode-switch":
      return (
        <ModeSwitchModal
          projectRoot={modal.projectRoot}
          projectName={modal.projectName}
          currentMode={modal.currentMode}
          onClose={closeModal}
        />
      );
    case "remove-item":
      return (
        <RemoveItemModal
          projectRoot={modal.projectRoot}
          projectName={modal.projectName}
          assetKind={modal.assetKind}
          assetName={modal.assetName}
          files={modal.files}
          onClose={closeModal}
        />
      );
    case "unregister":
      return (
        <UnregisterModal
          projectRoot={modal.projectRoot}
          projectName={modal.projectName}
          projectPathDisplay={modal.projectPath}
          onClose={closeModal}
        />
      );
    case "rollback-preview":
      return (
        <RollbackPreviewModal
          recordId={modal.recordId}
          title={modal.title}
          hasKeychain={modal.hasKeychain}
          onClose={closeModal}
        />
      );
    case "budget":
      return (
        <BudgetModal
          projectRoot={modal.projectRoot}
          projectName={modal.projectName}
          currentBudget={modal.currentBudget}
          onClose={closeModal}
        />
      );
    case "confirm-draft":
      return (
        <ConfirmDraftModal
          projectRoot={modal.projectRoot}
          projectName={modal.projectName}
          plan={modal.plan}
          warnings={modal.warnings}
          edits={modal.edits}
          appliedSnapshot={modal.appliedSnapshot}
          onClose={closeModal}
        />
      );
  }
}
