import { ChangeProposal } from '@table-tabs/ipc/change-proposal';

/** The agent proposal a table tab is showing as pending grid edits. */
export type ProposalReview = {
  readonly proposal: ChangeProposal;
  /** Whether its changes are in the grid's pending edits yet (they wait for the filtered page to load). */
  readonly loaded: boolean;
  /** Changes left out because their row is not on the page. */
  readonly missing: number;
};
