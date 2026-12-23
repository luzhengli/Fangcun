import { Fragment } from "react";
import { type ActiveModalState, useModals } from "@/state/modals";
import { AddAssetModal } from "./AddAssetModal";
import {
  BackupKeepModal,
  BindSourceModal,
  BudgetModal,
  ConfirmDraftModal,
  DemoteModal,
  GlobalRemoveModal,
  LocalSourceModal,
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

const modalIds = new WeakMap<object, number>();
let nextModalId = 1;

/** 每次 `openModal` 给一个新编号，上一个弹窗的状态和计划不会带到下一个。 */
function modalId(modal: object): number {
  const known = modalIds.get(modal);
  if (known !== undefined) return known;
  modalIds.set(modal, nextModalId);
  return nextModalId++;
}

/** 统一居中安全确认弹层宿主：所有高危/跨项目/供应链决策均经此 720px/460px 弹层闭环。 */
export function ModalHost() {
  const modal = useModals((s) => s.modal);
  const closeModal = useModals((s) => s.closeModal);

  if (!modal) return null;

  return <Fragment key={modalId(modal)}>{renderModal(modal, closeModal)}</Fragment>;
}

function renderModal(modal: Exclude<ActiveModalState, null>, closeModal: () => void) {
  switch (modal.kind) {
    case "add-asset":
      return (
        <AddAssetModal
          defaultProjectRoot={modal.defaultProjectRoot}
          defaultTab={modal.defaultTab}
          asset={modal.asset}
          assetKind={modal.assetKind}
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
          onApplied={modal.onApplied}
        />
      );
    case "upgrade":
      return (
        <UpgradeModal
          projectRoot={modal.projectRoot}
          asset={modal.asset}
          itemName={modal.itemName}
          onClose={closeModal}
          onApplied={modal.onApplied}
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
          onApplied={modal.onApplied}
        />
      );
    case "secret-migrate":
      return (
        <SecretMigrateModal
          findingId={modal.findingId}
          title={modal.title}
          onClose={closeModal}
          onApplied={modal.onApplied}
        />
      );
    case "demote":
      return (
        <DemoteModal
          assets={modal.assets}
          title={modal.title}
          usedByProjects={modal.usedByProjects}
          onClose={closeModal}
        />
      );
    case "global-remove":
      return <GlobalRemoveModal tool={modal.tool} items={modal.items} onClose={closeModal} />;
    case "backup-keep":
      return (
        <BackupKeepModal
          asset={modal.asset}
          findingId={modal.findingId}
          assetKind={modal.assetKind}
          projectRoot={modal.projectRoot}
          onClose={closeModal}
          onApplied={modal.onApplied}
        />
      );
    case "bind-source":
      return (
        <BindSourceModal asset={modal.asset} assetKind={modal.assetKind} onClose={closeModal} />
      );
    case "local-source":
      return <LocalSourceModal onClose={closeModal} />;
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
