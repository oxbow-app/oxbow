/** The sidebar's remembered layout: collapsed sections and the flex weight of each section. */
export type SidebarLayout = {
  collapsed: Record<SidebarSectionId, boolean>;
  weights: Record<SidebarSectionId, number>;
};

/** The sidebar's sections, top to bottom. */
export type SidebarSectionId = 'tables' | 'views' | 'objects' | 'queries';
